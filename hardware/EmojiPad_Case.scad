// EmojiPad enclosure — Guition JC4827W543C (4.3", 480 x 272, ESP32-S3)
//
// Open the Customizer to choose case_style and fastening, then select a part.
// "layout" puts both printed parts on the bed; "assembly" shows how they fit.
// "fit_test" is an open frame for checking your board before the full print.
// "fastener_test" is a small corner/socket and bezel coupon for checking fit.
//
// The original board measurements and 35-degree stand are retained. A 45-degree
// angle is available through tilt. Measure YOUR board, especially other variants.
// Screwless uses straight push-fit posts, not locking clips: tune post clearance
// on your machine before relying on retention. Do not force the bezel onto glass.
//
// Hardware in screw mode: four appropriate M3 heat-set inserts and M3x8
// countersunk screws. Check the insert dimensions; adjust insert_d/depth.
// Rubber feet recesses are provided on the angled body. Units: millimetres.

/* [Case] */
// Choose whether the screen lies flat or slopes towards the user.
case_style = "flat"; // [flat:Flat, angled:Angled]
// Auto: flat = screwless, angled = screws. Either can be overridden.
fastening = "auto"; // [auto:Automatic, screws:Screwed, screwless:Screwless]
// Both parts (print-ready), individual parts, an assembled preview or tests.
part = "layout"; // [layout:Print layout, body:Body, bezel:Bezel, assembly:Assembly, fit_test:Board fit test, fastener_test:Fastener fit test]
// Gap between the two parts in the print layout.
layout_gap = 13.2; // [5:0.2:30]

/* [Board - measure your board] */
pcb_w = 122;
pcb_h = 70;
pcb_t = 1.6;
pcb_r = 4;
hole_dx = 112.6;
hole_dy = 62.1;
hole_d = 3;
// Front PCB surface to display glass.
panel_t = 5;
active_w = 95.04;
active_h = 53.86;
active_dx = 0;
active_dy = 0;
// Clearance for rear components and connectors.
back_clear = 8;
// Extra pocket size in each total dimension (2 mm per side by default).
pocket_extra = 4;

/* [USB] */
usb_side = "left"; // [left, right, both]
// Positive y is towards the top of the screen.
usb_y = 5.5;
usb_w = 13;
usb_h = 9;
// Plug centre below the rear PCB surface.
usb_z = 2;

/* [Enclosure] */
// Screen angle measured from the desk; 35 is the original, 45 is optional.
tilt = 35; // [20:1:60]
base_t = 0; // [0:0.5:5]
wall = 8;
back_t = 2;
// Board-to-case clearance per side.
clear = 0.4;
corner_r = 6;

/* [Angled stand] */
// Keep the original weight-saving cavity and rear ventilation.
hollow_stand = true;
rear_vents = true;
stand_sole = 3;
relief_edge_x = 9;
relief_front = 5;
relief_rear = 6;
vent_d = 3;
vent_pitch = 5;
vent_count = 7; // [3,5,7,9]
vent_inset = 8;
feet_d = 8.5;
feet_depth = 1.2;

/* [Bezel] */
bezel_t = 2.5;
window_margin = 1.0;
// Bezel clears the glass and clamps the PCB mounting ears.
glass_gap = 0.3;

/* [Screwed fastening] */
// Measure the heat-set insert manufacturer's recommended hole.
insert_d = 4.9;
insert_depth = 7;
screw_d = 3.4;
csk_d = 6.6;

/* [Screwless fastening] */
// Independent socket and pin dimensions; the original design used 4.9 and 4.4.
socket_d = 4.9;
socket_depth = 7;
pin_clearance = 0.5; // [-0.2:0.05:0.8]
// Pin protrusion behind the bezel; leave clearance at the socket bottom.
pin_length = 4.5;
// Tapered insertion tip (does not change the main pin diameter).
pin_lead = 0.6;

/* [Hidden] */
$fn = 48;
eps = 0.02;
fit_bracket_t = 1.2;
angled = case_style == "angled";
screwed = fastening == "screws" || (fastening == "auto" && angled);
outer_w = pcb_w + 2 * (clear + wall);
outer_h = pcb_h + 2 * (clear + wall);
pcb_front_z = -(glass_gap + panel_t);
pcb_back_z = pcb_front_z - pcb_t;
floor_z = pcb_back_z - back_clear;
shell_d = -floor_z + back_t;
holes = [for (sx = [-1,1], sy = [-1,1])
    [sx * hole_dx / 2, sy * hole_dy / 2]];
// Original slightly inset corner locations: shared by screws, sockets and pins.
fasteners = [for (sx = [-1,1], sy = [-1,1])
    [sx * (outer_w / 2.02 - wall / 2), sy * (outer_h / 2.02 - wall / 2)]];
lift = shell_d * cos(tilt) + base_t;
stand_depth = outer_h * cos(tilt) + shell_d * sin(tilt);
stand_top = outer_h * sin(tilt) + lift;
body_depth = angled ? stand_depth : outer_h;
body_top = angled ? stand_top : shell_d;
hole_receiver_d = screwed ? insert_d : socket_d;
hole_receiver_depth = screwed ? insert_depth : socket_depth;
pin_d = socket_d - pin_clearance;
csk_depth = (csk_d - screw_d) / 2;
window_w = active_w + 2 * window_margin;
window_h = active_h + 2 * window_margin;

// Fail early on impossible settings rather than emitting a misleading mesh.
assert(case_style == "flat" || case_style == "angled", "Choose flat or angled");
assert(fastening == "auto" || fastening == "screws" || fastening == "screwless",
       "Choose auto, screws or screwless");
assert(tilt >= 20 && tilt <= 60, "Angled stand supports 20-60 degrees");
assert(pcb_t > 0.2 && hole_d > 0.4 && back_clear > 0 && back_t > 0,
       "Invalid board thickness, hole or enclosure depth");
assert(wall > 0 && clear >= 0 && corner_r > 0 && pcb_r > 0 &&
       2 * corner_r < min(outer_w,outer_h) &&
       2 * pcb_r < min(pcb_w,pcb_h), "Invalid wall or corner radius");
assert(hole_dx > 0 && hole_dx + hole_d <= pcb_w &&
       hole_dy > 0 && hole_dy + hole_d <= pcb_h, "Mounting holes outside PCB");
assert(pocket_extra >= 0 && pocket_extra < 2 * wall,
       "Pocket must leave a wall");
assert(bezel_t > 0 && layout_gap > 0 && glass_gap >= 0 && panel_t > 0,
       "Invalid bezel or layout");
assert(window_w + 2*abs(active_dx) + 2*bezel_t < outer_w &&
       window_h + 2*abs(active_dy) + 2*bezel_t < outer_h,
       "Chamfered window must fit the bezel");
assert(hole_receiver_d > 0 && hole_receiver_depth > 0 &&
       hole_receiver_depth < shell_d, "Receiver must leave a back wall");
assert(!screwed || (screw_d > 0 && csk_depth > 0 && csk_depth < bezel_t),
       "Countersink must fit the bezel");
assert(screwed || (pin_d > 0 && pin_length > pin_lead && pin_lead >= 0 &&
       2*pin_lead < pin_d && pin_length < socket_depth), "Invalid push-fit post");
assert(!angled || !hollow_stand ||
       (stand_sole > 0 && pcb_w > 2*relief_edge_x + 2*pcb_r &&
        stand_depth > relief_front + relief_rear + 2*pcb_r),
       "Invalid stand cavity");

// --- Shared geometry in screen coordinates ---------------------------------
module rrect(w,h,r) {
    offset(r) square([w-2*r,h-2*r],center=true);
}

module shell_solid() {
    translate([0,0,-shell_d])
        linear_extrude(shell_d) rrect(outer_w,outer_h,corner_r);
}

module pocket_profile() {
    offset(clear) rrect(pcb_w+pocket_extra,pcb_h+pocket_extra,pcb_r);
}

module pocket() {
    translate([0,0,floor_z])
        linear_extrude(-floor_z+1) pocket_profile();
}

module pcb_support(p) {
    translate([p[0],p[1],0]) {
        translate([0,0,floor_z-eps])
            cylinder(d=7,h=pcb_back_z-floor_z+eps);
        // Pin is shorter than the PCB thickness.
        translate([0,0,pcb_back_z-eps])
            cylinder(d=hole_d-0.4,h=pcb_t-0.2+eps);
    }
}

module standoffs() {
    for (p=holes) pcb_support(p);
}

module usb_cut() {
    sides = usb_side == "both" ? [-1,1] : usb_side == "right" ? [1] : [-1];
    for (s=sides)
        translate([s*(pcb_w/2+clear+wall/2),usb_y,pcb_back_z-usb_z])
            cube([wall+2,usb_w,usb_h],center=true);
}

module receiver() {
    translate([0,0,-hole_receiver_depth])
        cylinder(d=hole_receiver_d,h=hole_receiver_depth+1);
}

module receiver_holes() {
    for (p=fasteners) translate([p[0],p[1],0]) receiver();
}

// Screen-coordinate features translated into the angled desk coordinate frame.
module placed() {
    translate([0,0,lift]) rotate([tilt,0,0])
        translate([0,outer_h/2,0]) children();
}

// --- Body ------------------------------------------------------------------
module flat_body() {
    difference() {
        shell_solid();
        pocket();
        usb_cut();
        receiver_holes();
    }
    // Original flat brackets were embedded inside the back wall; the shared
    // standoffs have the same support height without those duplicate solids.
    standoffs();
}

module stand_blank() {
    hull() {
        placed() shell_solid();
        linear_extrude(max(base_t,0.2))
            projection() placed() shell_solid();
    }
}

module stand_relief() {
    // Reference geometry: approximately 104 x 69 mm at the original 35-degree
    // angle. Follow the new footprint when tilt changes (including 45 degrees).
    relief_h = stand_depth-relief_front-relief_rear-2*clear;
    relief_w = pcb_w-2*relief_edge_x;
    relief_y = (stand_depth+relief_front-relief_rear)/2;
    // Preserve the original ~45 mm relief height at 35 degrees and follow
    // the rear corner at higher angles; leave the sole and corner supports.
    relief_top = base_t+outer_h*sin(tilt)-1.8;
    translate([0,relief_y,stand_sole])
        linear_extrude(max(eps,relief_top-stand_sole))
            offset(clear) rrect(relief_w,relief_h,pcb_r);
}

module stand_vent_holes() {
    // Two rows of inclined holes, placed relative to the actual rear edge
    // rather than the hard-coded coordinates of the original 35-degree body.
    // The 75-degree axis and spacing are retained.
    upper_z = base_t+outer_h*sin(tilt)-vent_inset;
    for (z=[stand_sole,upper_z], i=[0:vent_count-1])
        translate([(i-(vent_count-1)/2)*vent_pitch,stand_depth+9,z])
            rotate([75,0,0]) cylinder(d=vent_d,h=20);
}

module angled_body() {
    difference() {
        stand_blank();
        placed() {
            pocket();
            usb_cut();
            receiver_holes();
        }
        for (sx=[-1,1], y=[10,stand_depth-10])
            translate([sx*(outer_w/2-12),y,-eps])
                cylinder(d=feet_d,h=feet_depth+eps);
        if (hollow_stand) stand_relief();
        if (hollow_stand && rear_vents) stand_vent_holes();
    }
    placed() standoffs();
}

// The angled body already has a bed-height base. The flat body's lowest
// plane is -shell_d, NOT floor_z-fit_bracket_t.
module body_print() {
    if (angled) angled_body();
    else translate([0,0,shell_d]) flat_body();
}

// --- Bezel -----------------------------------------------------------------
module countersunk_hole() {
    translate([0,0,-eps]) cylinder(d=screw_d,h=bezel_t+2*eps);
    translate([0,0,bezel_t-csk_depth])
        cylinder(d1=screw_d,d2=csk_d+2*eps,h=csk_depth+eps);
}

module push_post() {
    // Small lead-in on the free end; the rest preserves pin_d for fit tuning.
    union() {
        translate([0,0,-pin_length+pin_lead])
            cylinder(d=pin_d,h=pin_length-pin_lead+min(bezel_t/2,1.5));
        if(pin_lead>0)
            translate([0,0,-pin_length])
                cylinder(d1=pin_d-2*pin_lead,d2=pin_d,h=pin_lead+eps);
    }
}

module clamp_pad(p) {
    translate([p[0],p[1],pcb_front_z])
        difference() {
            cylinder(d=6,h=-pcb_front_z+eps);
            translate([0,0,-eps])
                cylinder(d=hole_d,h=pcb_t-0.1+eps);
        }
}

module window_cut() {
    // 45-degree bevel: opens up towards the viewer to avoid shadowing tiles.
    translate([active_dx,active_dy,0]) hull() {
        translate([0,0,-eps])
            linear_extrude(eps) rrect(window_w,window_h,1.5);
        translate([0,0,bezel_t])
            linear_extrude(eps) rrect(window_w+2*bezel_t,window_h+2*bezel_t,1.5+bezel_t);
    }
}

module bezel_model() {
    difference() {
        linear_extrude(bezel_t) rrect(outer_w,outer_h,corner_r);
        window_cut();
        if (screwed)
            for(p=fasteners) translate([p[0],p[1],0]) countersunk_hole();
    }
    for(p=holes) clamp_pad(p);
    if (!screwed)
        for(p=fasteners) translate([p[0],p[1],0]) push_post();
}

// The outside face is z=bezel_t in the assembled part. Rotate and translate
// by exactly bezel_t so that outside face is at Z=0, including in the layout.
// Rotation about Y retains the original flat model's print orientation.
module bezel_print() {
    translate([0,0,bezel_t]) rotate([0,180,0]) bezel_model();
}

// --- Test parts ------------------------------------------------------------
module fit_test_model() {
    // Exact body pocket and USB cut, with an open floor to save time/material.
    // Corner bridges support the board at its actual installed height.
    difference() {
        translate([0,0,floor_z-fit_bracket_t])
            linear_extrude(-floor_z+fit_bracket_t)
                rrect(outer_w,outer_h,corner_r);
        translate([0,0,floor_z-fit_bracket_t-eps])
            linear_extrude(-floor_z+fit_bracket_t+2*eps)
                pocket_profile();
        usb_cut();
        receiver_holes();
    }
    for (i=[0:len(holes)-1]) {
        p = holes[i];
        q = fasteners[i];
        hull() {
            for (pt=[p,q])
                translate([pt[0],pt[1],floor_z-fit_bracket_t])
                    cylinder(d=7,h=fit_bracket_t+eps);
        }
        pcb_support(p);
    }
}

module fastener_test() {
    // Same receiver depth and diameter, same bezel thickness and pin/hole.
    // Print both on the bed and assemble the coupon before printing the case.
    coupon_d = max([14,hole_receiver_d+6,csk_d+6,pin_d+6]);
    translate([-coupon_d/2-3,0,hole_receiver_depth+2])
        difference() {
            translate([0,0,-hole_receiver_depth-2])
                cylinder(d=coupon_d,h=hole_receiver_depth+2);
            receiver();
        }
    translate([coupon_d/2+3,0,bezel_t]) rotate([0,180,0]) {
        difference() {
            cylinder(d=coupon_d,h=bezel_t);
            if(screwed) countersunk_hole();
        }
        if(!screwed) push_post();
    }
}

// --- Outputs ---------------------------------------------------------------
module assembly() {
    // Glass stand-in is for preview only; never export this as a printed part.
    if (angled) {
        color("#3B4256") angled_body();
        placed() {
            color("#E8E8EC") bezel_model();
            color("#101420")
                translate([active_dx,active_dy,-glass_gap-0.6])
                    linear_extrude(0.6) square([active_w,active_h],center=true);
        }
    } else translate([0,0,shell_d]) {
        color("#3B4256") flat_body();
        color("#E8E8EC") bezel_model();
        color("#101420")
            translate([active_dx,active_dy,-glass_gap-0.6])
                linear_extrude(0.6) square([active_w,active_h],center=true);
    }
}

module print_layout() {
    // Shift the flat body to the same front edge convention as the stand;
    // both parts are then separated by a real gap, with both at Z=0.
    translate([0,angled?0:outer_h/2,0]) body_print();
    translate([0,body_depth+layout_gap+outer_h/2,0]) bezel_print();
}

if (part=="layout") print_layout();
else if (part=="body") body_print();
else if (part=="bezel") bezel_print();
else if (part=="fit_test") translate([0,0,-floor_z+fit_bracket_t]) fit_test_model();
else if (part=="fastener_test") fastener_test();
else if (part=="assembly") assembly();
else assert(false,"Unknown part");

echo(str(case_style," case | ",screwed?"screws":"screwless"," | ",
    "body footprint ",outer_w," x ",body_depth," mm | assembled height ",
    body_top+(angled?bezel_t*cos(tilt):bezel_t)," mm"));
