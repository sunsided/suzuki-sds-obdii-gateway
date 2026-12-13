// Enclosure for the SDS→CAN gateway, rev A board (74 × 54 mm).
// Parametric OpenSCAD — render the three parts with the `part` variable:
//   openscad -D part=\"base\"     -o base.stl     gateway_case.scad
//   openscad -D part=\"lid\"      -o lid.stl      gateway_case.scad
//   openscad -D part=\"usb_plug\" -o usb_plug.stl gateway_case.scad
//
// Splash-proof for a place under the seat, not waterproof: there is a drain hole.
// Mount it with the cables pointing down, so that the drain is the lowest point.
//
// Board dimensions and hole positions match hardware/kicad/gateway.kicad_pcb.
// The optional connectors J5 (GNSS) and J4 (I2C) sit behind thin panels in the
// wall: cut a panel out with a knife when you use that connector.
//
// Print: base and lid in ASA (or PETG; no PLA, the seat gets hot), 3 perimeters,
// 30% infill; the USB plug in TPU. All as exported, without supports.
// Screws, for plastic: 4x M2.5x6 pan head (board), 4x M2.5x12 countersunk (lid).
// Cables: 2x M12x1.5 gland with lock nut, LAPP SKINTOP ST-M 12 and GMP-GL-M 12.
// The glands seal the cables and hold them against a pull.
// Seal: 2 mm soft silicone sponge cord in the groove, about 35 cm.

part = "base"; // "base" | "lid" | "usb_plug" | "both" (preview)

/* ── parameters ─────────────────────────────────────────────── */
pcb_l = 74;        // PCB length
pcb_w = 54;        // PCB width
pcb_t = 1.6;
hole_inset = 4;    // M2.5 hole centre to both PCB edges
comp_h_top = 17;   // terminals need 13.8 mm, the gland nuts below the seal the rest
comp_h_bot = 2.5;  // leads and solder below PCB
wall = 4;          // carries the seal groove
floor_t = 2.0;
lid_t = 4.0;       // stiff enough to press the seal between the screws
clear = 0.6;       // PCB-to-wall clearance per side
standoff_h = comp_h_bot + 1.5;
standoff_d = 7;
screw_d = 2.1;     // pilot hole for M2.5 screws for plastic (TUNE: test print)
screw_head_d = 5.5;
pillar_d = 7.5;    // lid screw pillars in the corners
corner_r = 5;

// cable glands in one short face, WingMan (J2) and bike (J1)
gland_d = 12.4;    // hole for the M12 thread (TUNE: test print)
gland_wall = 2.4;  // wall left under the nut
gland_thread = 8;  // thread length of the gland
nut_w = 17.4;      // pocket across flats, the nut has 17 mm (TUNE: test print)
nut_t = 5;
cable_y = [18.2, 37.6]; // centres, from the PCB edge with the USB port
cable_z = 4.5;     // gland axis above PCB top face
cable_room = 20;   // between the wall and the PCB, for the loose wires

// seal groove in the top of the wall
seal_w = 2.2; seal_h = 1.4; // the 2 mm cord gets pressed by 0.6 mm

drain_d = 3;

// cut-out panels for J5 (GNSS) and J4 (I2C), next to the USB opening
port_x = [18.5, 30.6]; // connector centres, from the PCB edge at the cable side
port_w = [11.5, 9.5]; port_h = 7;
port_skin = 0.6;   // wall left to cut through

// room for the lid pillars beyond the antenna end of the PCB
end_room = 7;

// USB opening in the long side wall, big enough for the plug's plastic body
usb_w = 13.5; usb_h = 7.5;
usb_z = 1.6;       // centre of the receptacle above PCB top face
usb_x = 43.4;      // from the PCB edge at the cable side
usb_plug_fit = 0;  // plug minus opening (TUNE: raise it if the plug falls out)

/* ── derived ────────────────────────────────────────────────── */
in_l = cable_room + pcb_l + 2*clear + end_room;
in_w = pcb_w + 2*clear;
in_h = standoff_h + pcb_t + comp_h_top;
out_l = in_l + 2*wall;
out_w = in_w + 2*wall;
out_h = in_h + floor_t;
pcb_x = wall + cable_room + clear;
pcb_y = wall + clear;
pcb_top = floor_t + standoff_h + pcb_t;
pillar_inset = wall + pillar_d/2 - 0.5; // overlaps the walls
gland_z = pcb_top + cable_z;
nut_r = nut_w/2/cos(30);

assert(gland_wall + nut_t <= gland_thread, "gland thread too short for the nut");
assert(gland_z - nut_r >= floor_t, "nut pocket cuts into the floor");
assert(gland_z + nut_r <= out_h - seal_h - 0.8, "nut pocket cuts into the seal groove");
assert(cable_y[1] - cable_y[0] >= nut_w + 1, "gland nuts touch each other");
assert(pcb_y + cable_y[0] - nut_w/2 >= pillar_inset + pillar_d/2
    && pcb_y + cable_y[1] + nut_w/2 <= out_w - pillar_inset - pillar_d/2,
    "gland nut touches a lid pillar");

module rbox(l, w, h, r) {
    hull() for (x = [r, l-r], y = [r, w-r])
        translate([x, y]) cylinder(h=h, r=r, $fn=32);
}

module at_pcb_holes()
    for (x = [hole_inset, pcb_l-hole_inset], y = [hole_inset, pcb_w-hole_inset])
        translate([pcb_x + x, pcb_y + y]) children();

module at_pillars()
    for (x = [pillar_inset, out_l-pillar_inset], y = [pillar_inset, out_w-pillar_inset])
        translate([x, y]) children();

module at_glands()
    for (y = cable_y) translate([0, pcb_y + y, gland_z]) rotate([0, 90, 0]) children();

module seal_groove() {
    i = (wall - seal_w)/2;
    o = i + seal_w;
    translate([0, 0, out_h - seal_h]) difference() {
        translate([i, i]) rbox(out_l - 2*i, out_w - 2*i, seal_h + 1, corner_r - i);
        translate([o, o, -1]) rbox(out_l - 2*o, out_w - 2*o, seal_h + 3, corner_r - o);
    }
}

module base() {
    difference() {
        union() {
            difference() {
                rbox(out_l, out_w, out_h, corner_r);
                translate([wall, wall, floor_t]) rbox(in_l, in_w, out_h, corner_r-1);
            }
            at_pcb_holes() cylinder(h=floor_t + standoff_h, d=standoff_d, $fn=32);
            intersection() {
                at_pillars() cylinder(h=out_h, d=pillar_d, $fn=32);
                rbox(out_l, out_w, out_h, corner_r);
            }
        }
        // blind pilot holes, so that the floor stays closed
        at_pcb_holes() translate([0, 0, 1]) cylinder(h=out_h, d=screw_d, $fn=24);
        at_pillars() translate([0, 0, out_h - 10]) cylinder(h=11, d=screw_d, $fn=24);
        // glands (short face at x = 0); the pockets keep the nuts from turning
        // and stand on a corner, so that they print without supports
        at_glands() {
            translate([0, 0, -1]) cylinder(h=wall + 2, d=gland_d, $fn=64);
            translate([0, 0, gland_wall]) cylinder(h=wall, r=nut_r, $fn=6);
        }
        translate([-1, pcb_y + (cable_y[0] + cable_y[1])/2, floor_t + drain_d/2])
            rotate([0, 90, 0]) cylinder(h=wall + 2, d=drain_d, $fn=24);
        seal_groove();
        // USB opening (long face at y = 0)
        translate([pcb_x + usb_x - usb_w/2, -1, pcb_top + usb_z - usb_h/2])
            cube([usb_w, wall + 2, usb_h]);
        // J5 and J4 panels: thinned from the outside
        for (i = [0, 1])
            translate([pcb_x + port_x[i] - port_w[i]/2, -1, pcb_top - 1])
                cube([port_w[i], wall + 1 - port_skin, port_h]);
    }
}

// Printed upside down: the outer face is at z = 0.
module lid() {
    lip = 3;       // centres the lid; its long sides are ribs against bending
    lip_w = 1.6;
    difference() {
        union() {
            rbox(out_l, out_w, lid_t, corner_r);
            // inner lip that drops into the cavity, interrupted at pillars and glands
            translate([wall + 0.3, wall + 0.3, lid_t - 0.01]) difference() {
                rbox(in_l - 0.6, in_w - 0.6, lip, corner_r-1);
                translate([lip_w, lip_w, -1])
                    rbox(in_l - 0.6 - 2*lip_w, in_w - 0.6 - 2*lip_w, lip+2, corner_r-1);
                translate([-wall - 0.3, -wall - 0.3, -1])
                    at_pillars() cylinder(h=lip+2, d=pillar_d + 1, $fn=32);
                translate([-1, -1, -1]) cube([8, in_w + 2, lip + 2]);
            }
        }
        at_pillars() {
            translate([0, 0, -1]) cylinder(h=lid_t+lip+2, d=2.9, $fn=24);
            // countersink, on the outer face
            translate([0, 0, -0.01]) cylinder(h=1.5, d1=screw_head_d, d2=2.9, $fn=32);
        }
    }
}

// Printed on its flange, pushed into the USB opening from outside.
module usb_plug() {
    rim = 1.2;
    w = usb_w + usb_plug_fit;
    h = usb_h + usb_plug_fit;
    translate([-rim, -rim, 0]) cube([w + 2*rim, h + 2*rim, 2]);
    cube([w, h, 2 + wall - 0.5]);
}

if (part == "base") base();
if (part == "lid") lid();
if (part == "usb_plug") usb_plug();
if (part == "both") {
    base();
    translate([0, out_w + 8, 0]) lid();
    translate([0, -usb_h - 8, 0]) usb_plug();
}
