use std::env;
use std::path::Path;
use std::process::ExitCode;

fn main() -> ExitCode {
    let mut args = env::args().skip(1);
    let Some(root) = args.next() else {
        eprintln!("usage: verus_scan <verified-crate>");
        return ExitCode::from(2);
    };
    let root = Path::new(&root);
    let mut errs = verus_scan::check_sources(&root.join("src"));
    errs.extend(verus_scan::check_expanded_crate(root));
    if errs.is_empty() {
        println!("verus expanded allowlist accepted {}", root.display());
        ExitCode::SUCCESS
    } else {
        for err in &errs {
            eprintln!("{err}");
        }
        ExitCode::from(1)
    }
}
