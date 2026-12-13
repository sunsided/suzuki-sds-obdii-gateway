//! Suzuki SDS (K-Line) → OBD-II/CAN gateway firmware for ESP32-C3.
//!
//! Task layout:
//! * `sds_poller` — K-Line client, refreshes shared snapshot at 6–7 Hz
//! * `obd_server` — emulated OBD-II ECU on TWAI @ 500 kbit/s
//! * `net_task` / `dhcp_server` / `http_server` — Wi-Fi debug console
//!
//! Pin map and all firmware tunables: src/config.rs.

#![no_std]
#![no_main]

mod config;
mod state;
mod tasks {
    pub mod console;
    pub mod obd_server;
    pub mod sds_poller;
}

use core::net::Ipv4Addr;
use core::str::FromStr;

use embassy_executor::Spawner;
use embassy_net::{Ipv4Cidr, StackResources, StaticConfigV4};
use esp_backtrace as _;
use esp_hal::clock::CpuClock;
use esp_hal::interrupt::software::SoftwareInterruptControl;
use esp_hal::peripherals::WIFI;
use esp_hal::rng::Rng;
use esp_hal::timer::timg::TimerGroup;
use esp_hal::twai::{self, TwaiMode};
use esp_hal::uart::{Config as UartConfig, RxConfig, Uart};
use esp_radio::wifi::ap::AccessPointConfig;
use esp_radio::wifi::{
    AuthenticationMethod, Config as WifiConfig, ControllerConfig, WifiController, WifiError,
};
use static_cell::StaticCell;

use crate::state::SharedState;

esp_bootloader_esp_idf::esp_app_desc!();

static STATE: SharedState = SharedState::new();

#[esp_rtos::main]
async fn main(spawner: Spawner) {
    esp_println::logger::init_logger_from_env();
    let peripherals = esp_hal::init(esp_hal::Config::default().with_cpu_clock(CpuClock::max()));

    // esp-radio needs a heap; everything else in this firmware is static.
    esp_alloc::heap_allocator!(size: 96 * 1024);

    let timg0 = TimerGroup::new(peripherals.TIMG0);
    let sw_int = SoftwareInterruptControl::new(peripherals.SW_INTERRUPT);
    esp_rtos::start(timg0.timer0, sw_int.software_interrupt0);

    // ── K-Line UART ────────────────────────────────────────────────────
    // 10,400 baud 8N1 toward the TLIN1027. Small RX FIFO threshold keeps
    // latency low at this slow baud rate.
    let uart_config = UartConfig::default()
        .with_baudrate(sds::timing::BAUD)
        .with_rx(RxConfig::default().with_fifo_full_threshold(1));
    let uart = Uart::new(peripherals.UART1, uart_config)
        .expect("uart init")
        .with_tx(peripherals.GPIO4)
        .with_rx(peripherals.GPIO5)
        .into_async();

    // ── TWAI / CAN ─────────────────────────────────────────────────────
    // 500 kbit/s toward the SN65HVD230. No hardware filter: total OBD scan
    // traffic is tiny and software dispatch keeps 0x7DF/0x7E0 handling in
    // one place.
    let twai_config = twai::TwaiConfiguration::new(
        peripherals.TWAI0,
        peripherals.GPIO7, // RX
        peripherals.GPIO6, // TX
        twai::BaudRate::B500K,
        TwaiMode::Normal,
    )
    .into_async();
    let twai = twai_config.start();

    spawner.spawn(tasks::sds_poller::sds_poller(uart, &STATE).unwrap());
    spawner.spawn(tasks::obd_server::obd_server(twai, &STATE).unwrap());

    // The console is a debugging aid: without it the gateway still works.
    let _wifi = match start_console(&spawner, peripherals.WIFI) {
        Ok(controller) => Some(controller),
        Err(e) => {
            log::error!("wifi init failed, running without console: {e:?}");
            None
        }
    };

    // Returning would drop the controller, and that switches Wi-Fi off.
    core::future::pending::<()>().await
}

/// Bring up the Wi-Fi access point and spawn the debug console tasks.
///
/// The access point only lives as long as the returned controller.
///
/// # Errors
///
/// Returns the driver error if Wi-Fi cannot be initialised; no console task
/// is running in that case.
fn start_console(
    spawner: &Spawner,
    wifi: WIFI<'static>,
) -> Result<WifiController<'static>, WifiError> {
    let ap_config = WifiConfig::AccessPoint(
        AccessPointConfig::default()
            .with_ssid(config::console::SSID)
            .with_auth_method(AuthenticationMethod::Wpa2Personal)
            .with_password(config::console::PASSWORD.into()),
    );
    let (controller, interfaces) = esp_radio::wifi::new(
        wifi,
        ControllerConfig::default().with_initial_config(ap_config),
    )?;

    let gw_ip = Ipv4Addr::from_str(config::console::GW_IP).unwrap();
    let net_config = embassy_net::Config::ipv4_static(StaticConfigV4 {
        address: Ipv4Cidr::new(gw_ip, 24),
        gateway: Some(gw_ip),
        dns_servers: Default::default(),
    });

    let rng = Rng::new();
    let seed = ((rng.random() as u64) << 32) | rng.random() as u64;

    static RESOURCES: StaticCell<StackResources<4>> = StaticCell::new();
    let (stack, runner) = embassy_net::new(
        interfaces.access_point,
        net_config,
        RESOURCES.init(StackResources::new()),
        seed,
    );

    spawner.spawn(tasks::console::net_task(runner).unwrap());
    spawner.spawn(tasks::console::dhcp_server(stack).unwrap());
    spawner.spawn(tasks::console::http_server(stack, &STATE).unwrap());

    log::info!(
        "gateway up — AP `{}`, console http://{}/",
        config::console::SSID,
        config::console::GW_IP
    );

    Ok(controller)
}

/// Called by `esp-backtrace` after a panic has been printed. Resets the chip:
/// on the bike a restart beats a dead gateway.
#[no_mangle]
extern "Rust" fn custom_halt() -> ! {
    esp_hal::system::software_reset()
}
