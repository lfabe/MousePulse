//! Run from a console after moving the mouse. No DB, tray or settings.
fn main() {
    let sources = mousepulse::hardware::discover().expect("Raw Input inventory");
    for s in sources {
        println!("{} via {} (shared={})", s.name, s.transport, s.shared);
        if let Some(ch) = s.channel {
            let before = ch.side_buttons();
            println!("{:?}", ch.read(true));
            if let Some(before) = before {
                let after = ch.side_buttons();
                println!("HID++ side control reports before: {before:02x?}, after: {after:02x?}");
                assert_eq!(Some(before), after);
            }
        }
    }
}
