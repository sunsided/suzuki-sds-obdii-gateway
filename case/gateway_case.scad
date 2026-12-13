// Enclosure for the SDS→CAN gateway, rev A board (74 × 54 mm).
// Parametric OpenSCAD — render base and lid with the `part` variable:
//   openscad -D part=\"base\" -o base.stl gateway_case.scad
//   openscad -D part=\"lid\"  -o lid.stl  gateway_case.scad
//
// Board dimensions and hole positions match hardware/kicad/gateway.kicad_pcb.
// The optional connectors J5 (GNSS) and J4 (I2C) sit behind thin panels in the
// wall: cut a panel out with a knife when you use that connector.
//
// Print: PETG or ASA (under-seat heat, no PLA!), 3 perimeters, 30% infill,
// both parts as exported, without supports.
// Screws, for plastic: 4× M2.5×6 pan head (board), 4× M2.5×10 countersunk (lid).
//
// Cable pull protection: push each cable through its hole, lay the sheath on the
// saddle and pull a zip tie (up to 4.5 mm wide) through the tunnel and around the
// sheath. Strip the sheath only after the saddle, and leave the wires to the
// terminals a little slack, so that a pull ends at the zip tie.

part = "base"; // "base" | "lid" | "both" (preview)

/* ── parameters ─────────────────────────────────────────────── */
pcb_l = 74;        // PCB length
pcb_w = 54;        // PCB width
pcb_t = 1.6;
hole_inset = 4;    // M2.5 hole centre to both PCB edges
comp_h_top = 14.5; // tallest component above PCB: terminals, 13.8 mm
comp_h_bot = 2.5;  // leads and solder below PCB
wall = 2.4;
floor_t = 2.0;
lid_t = 3.0;
clear = 0.6;       // PCB-to-wall clearance per side
standoff_h = comp_h_bot + 1.5;
standoff_d = 7;
screw_d = 2.1;     // pilot hole for M2.5 screws for plastic (TUNE: test print)
screw_head_d = 5.5;
pillar_d = 7.5;    // lid screw pillars in the corners
corner_r = 3;

// cable entry: two round holes in one short face, bike (J1) and WingMan (J2)
cable_d = 6.5;     // cable sheath diameter (TUNE: measure actual cable)
cable_y = [17.8, 38.7]; // centres of J2 and J1, from the PCB edge with the USB port
cable_z = 5;       // cable axis above PCB top face, level with the wire openings
cable_room = 24;   // between the wall and the PCB: saddle plus loose wires
saddle_x = 4;      // gap between wall and saddle
saddle_l = 9;
tie_w = 5; tie_h = 2.5; // zip tie tunnel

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

// block under the cable sheath, with a groove on top and a zip tie tunnel
module saddle() {
    top = pcb_top + cable_z - cable_d/2 + 1.5;
    difference() {
        translate([0, -cable_d/2 - 1.5, floor_t - 0.01])
            cube([saddle_l, cable_d + 3, top - floor_t]);
        translate([-1, 0, pcb_top + cable_z]) rotate([0, 90, 0])
            cylinder(h=saddle_l + 2, d=cable_d, $fn=48);
        translate([(saddle_l - tie_w)/2, -cable_d, pcb_top + cable_z - cable_d/2 - 2 - tie_h])
            cube([tie_w, 2*cable_d, tie_h]);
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
            for (y = cable_y) translate([wall + saddle_x, pcb_y + y, 0]) saddle();
        }
        // blind pilot holes, so that the floor stays closed
        at_pcb_holes() translate([0, 0, 1]) cylinder(h=out_h, d=screw_d, $fn=24);
        at_pillars() translate([0, 0, out_h - 10]) cylinder(h=11, d=screw_d, $fn=24);
        // cable holes (short face at x = 0)
        for (y = cable_y)
            translate([-1, pcb_y + y, pcb_top + cable_z]) rotate([0, 90, 0])
                cylinder(h=wall + 2, d=cable_d + 0.5, $fn=48);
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
    lip = 1.2;
    lip_w = 1.6;   // ring only: a solid lip would press on tall components
    difference() {
        union() {
            rbox(out_l, out_w, lid_t, corner_r);
            // inner lip that drops into the cavity, interrupted at the pillars
            translate([wall + 0.3, wall + 0.3, lid_t - 0.01]) difference() {
                rbox(in_l - 0.6, in_w - 0.6, lip, corner_r-1);
                translate([lip_w, lip_w, -1])
                    rbox(in_l - 0.6 - 2*lip_w, in_w - 0.6 - 2*lip_w, lip+2, corner_r-1);
                translate([-wall - 0.3, -wall - 0.3, -1])
                    at_pillars() cylinder(h=lip+2, d=pillar_d + 1, $fn=32);
            }
        }
        at_pillars() {
            translate([0, 0, -1]) cylinder(h=lid_t+lip+2, d=2.9, $fn=24);
            translate([0, 0, -0.01]) cylinder(h=1.5, d1=screw_head_d, d2=2.9, $fn=32);
        }
    }
}

if (part == "base") base();
if (part == "lid") lid();
if (part == "both") {
    base();
    translate([0, out_w + 8, 0]) lid();
}
