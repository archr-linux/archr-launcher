use std::path::Path;

fn main() {
    let args: Vec<String> = std::env::args().skip(1).collect();
    match args.iter().map(String::as_str).collect::<Vec<_>>()[..] {
        ["play", pid] => {
            if let Ok(pid) = pid.parse() {
                archr_panel::play::outlive_the_session();
                archr_panel::play::run(Path::new("/"), pid);
            }
        }
        _ => {
            eprintln!("usage: archr-panel play <pid>");
            std::process::exit(2);
        }
    }
}
