use std::env;
use std::path::Path;
use std::process::ExitCode;

fn main() -> ExitCode {
    let mut args = env::args().skip(1);
    let Some(root) = args.next() else {
        eprintln!("usage: verus_scan <sources>");
        return ExitCode::from(2);
    };
    let errs = verus_scan::check_sources(Path::new(&root));
    if errs.is_empty() {
        println!("narrow verus scan accepted {}", root);
        ExitCode::SUCCESS
    } else {
        for err in &errs {
            eprintln!("{err}");
        }
        ExitCode::from(1)
    }
}
