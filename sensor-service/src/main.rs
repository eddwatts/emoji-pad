#[cfg(any(test, all(windows, target_arch = "x86_64")))]
mod wake;
#[cfg(all(windows, target_arch = "x86_64"))]
mod win;
#[cfg(all(windows, target_arch = "x86_64"))]
mod pawnio;
#[cfg(any(test, all(windows, target_arch = "x86_64")))]
mod math;
#[cfg(any(test, all(windows, target_arch = "x86_64")))]
mod protocol;
#[cfg(all(windows, target_arch = "x86_64"))]
mod acpi;
#[cfg(all(windows, target_arch = "x86_64"))]
mod sensor;
#[cfg(all(windows, target_arch = "x86_64"))]
mod nvml;
#[cfg(all(windows, target_arch = "x86_64"))]
mod usb;
#[cfg(all(windows, target_arch = "x86_64"))]
mod runtime;
#[cfg(all(windows, target_arch = "x86_64"))]
mod pipe;

#[cfg(all(windows, target_arch = "x86_64"))]
fn main() {
    let args:Vec<String>=std::env::args().skip(1).collect();
    let result=match args.first().map(String::as_str) {
        Some("--probe")=>win::run(),
        Some("--service") if args.len()==1=>runtime::dispatch(),
        Some("--list-devices") if args.len()==1=>usb::list_devices(),
        Some("--console") if args.len()==1=>runtime::console(),
        _=>{println!("EmojiPad Rust Sensor Service {}\n  --console       run telemetry until Ctrl+C\n  --service       Windows SCM entry point\n  --list-devices  metadata only, no serial opens\n  --probe --help  original standalone diagnostics",env!("CARGO_PKG_VERSION"));Ok(())}
    };
    if let Err(e)=result {eprintln!("{e}");std::process::exit(1);}
}
#[cfg(not(all(windows, target_arch = "x86_64")))]
fn main() { eprintln!("This service requires x64 Windows 10 or 11."); }
