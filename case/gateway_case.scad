// Enclosure for the SDS→CAN gateway, rev A board (60 × 45 mm).
// Parametric OpenSCAD — render lid and base with the `part` variable:
//   openscad -D part=\"base\" -o base.stl gateway_case.scad
//   openscad -D part=\"lid\"  -o lid.stl  gateway_case.scad
//
// TUNE: all dimensions below are provisional until the PCB is routed.
// Update pcb_* and standoff positions from the final board outline.
// Print: PETG or ASA (under-seat heat!), 3 perimeters, 30% infill.

part = "base"; // "base" | "lid" | "both" (preview)

/* ── parameters ─────────────────────────────────────────────── */
pcb_l = 60;        // PCB length  (TUNE: from layout)
pcb_w = 45;        // PCB width   (TUNE: from layout)
pcb_t = 1.6;
comp_h_top = 12;   // tallest component above PCB (U4 module, terminals)
comp_h_bot = 2;    // solder side clearance
wall = 2.4;
floor_t = 2.0;
lid_t = 2.0;
clear = 0.6;       // PCB-to-wall clearance per side
standoff_h = comp_h_bot + 2;
standoff_d = 7;
screw_d = 2.6;     // M2.5 self-tapping into plastic (TUNE: inserts?)
screw_head_d = 5.5;
corner_r = 3;

// cable exits: two slots on one short face (bike + WingMan pigtails)
cable_d = 6.5;     // pigtail sheath diameter (TUNE: measure actual cable)
cable_spacing = 20;

// USB access notch in the side wall (flashing without opening the case)
usb_w = 10; usb_h = 4;
usb_z_offset = 1;  // above PCB top face
usb_y_offset = 15; // from board edge, along the long side (TUNE: from layout)

/* ── derived ────────────────────────────────────────────────── */
in_l = pcb_l + 2*clear;
in_w = pcb_w + 2*clear;
in_h = standoff_h + pcb_t + comp_h_top + 1;
out_l = in_l + 2*wall;
out_w = in_w + 2*wall;
out_h = in_h + floor_t;

module rbox(l, w, h, r) {
    hull() for (x = [r, l-r], y = [r, w-r])
        translate([x, y]) cylinder(h=h, r=r, $fn=32);
}

module standoffs(hole=true) {
    inset = standoff_d/2 + 0.8;
    for (x = [inset, in_l-inset], y = [inset, in_w-inset])
        translate([x, y])
            if (hole)
                cylinder(h=standoff_h+pcb_t+10, d=screw_d, $fn=16);
            else
                cylinder(h=standoff_h, d=standoff_d, $fn=32);
}

module base() {
    difference() {
        rbox(out_l, out_w, out_h, corner_r);
        // cavity
        translate([wall, wall, floor_t]) rbox(in_l, in_w, out_h, corner_r-1);
        // cable slots (short face at x = 0), open to the top for assembly
        for (i = [-0.5, 0.5])
            translate([-1, out_w/2 + i*cable_spacing, floor_t + standoff_h + pcb_t + 2])
                rotate([0, 90, 0]) cylinder(h=wall+2, d=cable_d, $fn=24);
        for (i = [-0.5, 0.5])
            translate([-1, out_w/2 + i*cable_spacing - cable_d/2, floor_t + standoff_h + pcb_t + 2])
                cube([wall+2, cable_d, out_h]);
        // USB notch (long face at y = 0)
        translate([wall + clear + usb_y_offset - usb_w/2, -1,
                   floor_t + standoff_h + pcb_t + usb_z_offset])
            cube([usb_w, wall+2, usb_h]);
    }
    translate([wall, wall, floor_t]) standoffs(hole=false);
    // screw pilot holes through standoffs
}

module base_with_holes() {
    difference() {
        base();
        translate([wall, wall, -1]) standoffs(hole=true);
    }
}

module lid() {
    lip = 1.2;
    lip_w = 1.6;   // ring only: a solid lip would press on tall components
    difference() {
        union() {
            rbox(out_l, out_w, lid_t, corner_r);
            // inner lip that drops into the cavity
            translate([wall + 0.3, wall + 0.3, lid_t]) difference() {
                rbox(in_l - 0.6, in_w - 0.6, lip, corner_r-1);
                translate([lip_w, lip_w, -1])
                    rbox(in_l - 0.6 - 2*lip_w, in_w - 0.6 - 2*lip_w, lip+2, corner_r-1-lip_w);
            }
        }
        // screw through-holes + countersink
        inset = standoff_d/2 + 0.8 + wall;
        for (x = [inset, out_l-inset], y = [inset, out_w-inset])
            translate([x, y]) {
                translate([0, 0, -1]) cylinder(h=lid_t+lip+2, d=screw_d+0.6, $fn=16);
                translate([0, 0, -0.01]) cylinder(h=1.6, d=screw_head_d, $fn=24);
            }
        // cable slot clearance in the lip (matches base slots)
        for (i = [-0.5, 0.5])
            translate([-1, out_w/2 + i*cable_spacing - cable_d/2 - 0.3 + wall*0 , lid_t])
                cube([wall + 4, cable_d + 0.6, lip + 1]);
    }
}

if (part == "base") base_with_holes();
if (part == "lid") lid();
if (part == "both") {
    base_with_holes();
    translate([0, out_w + 8, 0]) lid();
}
