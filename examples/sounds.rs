//! Lists what Scenes finds on this PC: outputs, microphones, and which screens say how bright they are. It only reads.

use scenes::{scene::Speaker, switch, system::System, windows_system::Pc};

fn main() {
    let mut pc = Pc::new();
    let outputs = pc.outputs();
    for o in outputs.iter().chain(&pc.mics()) {
        println!("{:<34} {:<9} {}", o.name, format!("{:?}", o.kind), if o.off { "switched off" } else { "on" });
    }
    for which in [Speaker::Headset, Speaker::Speakers] {
        println!("{which:?}: {:?}", switch::could_be(&outputs, which, None).iter().map(|o| &o.name).collect::<Vec<_>>());
    }
    println!("Brightness: {:?}", pc.brightness());
    println!("Clock: {:?}, weekday {}", pc.clock(), pc.clock().weekday());
}
