//! Wi-Fi debug console: WPA2 AP + tiny hand-rolled HTTP server.
//!
//! Connect to the `vstrom-gw` AP and open http://192.168.4.1/
//!
//! Endpoints:
//! * `GET /`           — live dashboard (self-refreshing HTML)
//! * `GET /state.json` — current snapshot, DTCs, stats
//! * `GET /log.txt`    — raw K-Line frame ring buffer (frame number, ms, hex)
//!
//! Deliberately not a framework: a scan tool serves three static-ish routes;
//! plain `TcpSocket` keeps the dependency surface (and blind-build risk) low.

use core::fmt::Write as _;
use core::net::Ipv4Addr;
use core::str::FromStr;

use embassy_net::tcp::TcpSocket;
use embassy_net::{IpListenEndpoint, Runner, Stack};
use embassy_time::{Duration, Timer};
use embedded_io_async::Write as _;
use portable_atomic::Ordering;
use sds::dtc::DtcList;

use crate::config::console as cfg;
use crate::state::{Dir, SharedState};

#[embassy_executor::task]
pub async fn net_task(mut runner: Runner<'static, esp_radio::wifi::Interface<'static>>) {
    runner.run().await
}

/// Minimal DHCP server so phones/laptops get an address on the AP.
/// Straight from the esp-hal embassy_access_point example.
#[embassy_executor::task]
pub async fn dhcp_server(stack: Stack<'static>) {
    use core::net::SocketAddrV4;
    use edge_dhcp::io::{self, DEFAULT_SERVER_PORT};
    use edge_dhcp::server::{Server, ServerOptions};
    use edge_nal::UdpBind;
    use edge_nal_embassy::{Udp, UdpBuffers};

    let ip = Ipv4Addr::from_str(cfg::GW_IP).unwrap();
    let mut buf = [0u8; 1500];
    let mut gw_buf = [Ipv4Addr::UNSPECIFIED];

    let buffers = UdpBuffers::<3, 1024, 1024, 10>::new();
    let unbound = Udp::new(stack, &buffers);
    let mut socket = match unbound
        .bind(core::net::SocketAddr::V4(SocketAddrV4::new(
            Ipv4Addr::UNSPECIFIED,
            DEFAULT_SERVER_PORT,
        )))
        .await
    {
        Ok(s) => s,
        Err(e) => {
            log::error!("dhcp bind failed: {e:?}");
            return;
        }
    };

    loop {
        _ = io::server::run(
            &mut Server::<_, 8>::new_with_et(ip),
            &ServerOptions::new(ip, Some(&mut gw_buf)),
            &mut socket,
            &mut buf,
        )
        .await
        .inspect_err(|e| log::warn!("dhcp error: {e:?}"));
        Timer::after(Duration::from_millis(500)).await;
    }
}

#[embassy_executor::task]
pub async fn http_server(stack: Stack<'static>, state: &'static SharedState) {
    let mut rx_buffer = [0u8; 1024];
    let mut tx_buffer = [0u8; 4096];

    stack.wait_config_up().await;
    log::info!("console: http://{}:{}/", cfg::GW_IP, cfg::PORT);

    loop {
        let mut socket = TcpSocket::new(stack, &mut rx_buffer, &mut tx_buffer);
        socket.set_timeout(Some(Duration::from_secs(10)));

        if socket
            .accept(IpListenEndpoint {
                addr: None,
                port: cfg::PORT,
            })
            .await
            .is_err()
        {
            continue;
        }

        // Read the request head (we only care about the request line).
        let mut req = [0u8; 512];
        let mut used = 0;
        loop {
            match socket.read(&mut req[used..]).await {
                Ok(0) => break,
                Ok(n) => {
                    used += n;
                    if req[..used].windows(4).any(|w| w == b"\r\n\r\n") || used == req.len() {
                        break;
                    }
                }
                Err(_) => break,
            }
        }

        let path = request_path(&req[..used]).unwrap_or("/");
        let result = match path {
            "/state.json" => serve_state(&mut socket, state).await,
            "/log.txt" => serve_log(&mut socket, state).await,
            _ => serve_index(&mut socket).await,
        };
        if let Err(e) = result {
            log::debug!("console tx error: {e:?}");
        }

        let _ = socket.flush().await;
        socket.close();
        // Give the FIN a moment before the buffers are reused.
        Timer::after(Duration::from_millis(50)).await;
        socket.abort();
    }
}

fn request_path(head: &[u8]) -> Option<&str> {
    let head = core::str::from_utf8(head).ok()?;
    let line = head.lines().next()?;
    line.split(' ').nth(1)
}

type TcpError = embassy_net::tcp::Error;

async fn write_head(socket: &mut TcpSocket<'_>, content_type: &str) -> Result<(), TcpError> {
    socket
        .write_all(b"HTTP/1.0 200 OK\r\nContent-Type: ")
        .await?;
    socket.write_all(content_type.as_bytes()).await?;
    socket.write_all(b"\r\nConnection: close\r\n\r\n").await
}

async fn serve_index(socket: &mut TcpSocket<'_>) -> Result<(), TcpError> {
    write_head(socket, "text/html").await?;
    socket.write_all(INDEX_HTML.as_bytes()).await
}

async fn serve_state(
    socket: &mut TcpSocket<'_>,
    state: &'static SharedState,
) -> Result<(), TcpError> {
    let snap = state.snapshot().await;
    let dtcs = state.dtcs().await;
    let mut body = heapless::String::<1024>::new();

    let _ = write!(
        body,
        "{{\"link\":{},\"valid\":{},\"rpm\":{},\"speed_kmh\":{},\"ect_c\":{},\"iat_c\":{},\
         \"tps_pct\":{},\"iap_kpa\":{},\"baro_kpa\":{},\"batt_mv\":{},\"gear\":{},\"dtcs\":",
        state.link_up(),
        snap.valid,
        snap.rpm,
        snap.speed_kmh,
        snap.ect_c,
        snap.iat_c,
        snap.tps_pct,
        snap.iap_kpa,
        snap.baro_kpa,
        snap.batt_mv,
        snap.gear,
    );
    write_dtcs(&mut body, dtcs.as_ref());
    let _ = write!(
        body,
        ",\"stats\":{{\"polls_ok\":{},\"sds_errors\":{},\"reinits\":{},\"obd_rx\":{},\"obd_tx\":{}}}}}",
        state.stats.sds_polls_ok.load(Ordering::Relaxed),
        state.stats.sds_errors.load(Ordering::Relaxed),
        state.stats.sds_reinits.load(Ordering::Relaxed),
        state.stats.obd_requests.load(Ordering::Relaxed),
        state.stats.obd_responses.load(Ordering::Relaxed),
    );

    write_head(socket, "application/json").await?;
    socket.write_all(body.as_bytes()).await
}

/// Append the DTCs as a JSON array of codes, or `null` while unknown.
fn write_dtcs(body: &mut heapless::String<1024>, dtcs: Option<&DtcList>) {
    let Some(dtcs) = dtcs else {
        let _ = write!(body, "null");
        return;
    };

    let _ = write!(body, "[");
    for (i, d) in dtcs.iter().enumerate() {
        let (letter, dg) = d.display();
        let comma = if i > 0 { "," } else { "" };
        let _ = write!(
            body,
            "{comma}\"{letter}{:X}{:X}{:X}{:X}\"",
            dg[0], dg[1], dg[2], dg[3]
        );
    }

    let _ = write!(body, "]");
}

async fn serve_log(
    socket: &mut TcpSocket<'_>,
    state: &'static SharedState,
) -> Result<(), TcpError> {
    write_head(socket, "text/plain").await?;
    // Format each entry under the lock, then write without holding it. The
    // poller keeps logging meanwhile: overwritten frames show up as gaps in
    // the frame numbers.
    let mut line = heapless::String::<256>::new();
    let frames = state.frame_log.lock().await.held();
    for n in frames {
        line.clear();
        {
            let log = state.frame_log.lock().await;
            let Some(e) = log.get(n) else {
                continue;
            };
            let dir = if e.dir == Dir::Tx { "TX" } else { "RX" };
            let _ = write!(line, "{n:>8} {:>10} {dir} ", e.at_ms);
            for b in &e.data[..(e.len as usize).min(64)] {
                let _ = write!(line, "{b:02X} ");
            }
            let _ = write!(line, "\r\n");
        }
        socket.write_all(line.as_bytes()).await?;
    }
    Ok(())
}

const INDEX_HTML: &str = r#"<!doctype html><html><head><meta charset="utf-8">
<meta name="viewport" content="width=device-width,initial-scale=1">
<title>V-Strom Gateway</title>
<style>
body{font-family:system-ui,sans-serif;background:#111;color:#eee;margin:2rem}
h1{font-size:1.2rem}table{border-collapse:collapse}
td,th{padding:.3rem .8rem;border-bottom:1px solid #333;text-align:left}
.bad{color:#f66}.ok{color:#6f6}a{color:#8cf}
</style></head><body>
<h1>Suzuki SDS &rarr; OBD2 gateway</h1>
<p>K-Line: <span id="link">?</span></p>
<table id="t"></table>
<p>DTCs: <span id="dtcs">-</span></p>
<p id="stats"></p>
<p><a href="/log.txt">raw K-Line frame log</a> &middot; <a href="/state.json">state.json</a></p>
<script>
async function tick(){
 try{
  const s=await (await fetch('/state.json')).json();
  document.getElementById('link').innerHTML=s.link?'<span class="ok">up</span>':'<span class="bad">down</span>';
  const rows=[['RPM',s.rpm],['Speed',s.speed_kmh+' km/h'],['Gear',s.gear],
   ['Coolant',s.ect_c+' &deg;C'],['Intake air',s.iat_c+' &deg;C'],['TPS',s.tps_pct+' %'],
   ['IAP',s.iap_kpa+' kPa'],['Baro',s.baro_kpa+' kPa'],['Battery',(s.batt_mv/1000).toFixed(2)+' V']];
  document.getElementById('t').innerHTML=rows.map(r=>`<tr><th>${r[0]}</th><td>${r[1]}</td></tr>`).join('');
  document.getElementById('dtcs').textContent=!s.dtcs?'unknown':s.dtcs.length?s.dtcs.join(', '):'none';
  const st=s.stats;
  document.getElementById('stats').textContent=
   `polls ${st.polls_ok} / errors ${st.sds_errors} / reinits ${st.reinits} / OBD ${st.obd_rx}→${st.obd_tx}`;
 }catch(e){document.getElementById('link').textContent='console unreachable';}
}
setInterval(tick,500);tick();
</script></body></html>"#;
