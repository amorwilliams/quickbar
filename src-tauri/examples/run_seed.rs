//! One-shot: cargo run --example run_seed -- <builtin_tools_dir> <data_tools_dir>
fn main() {
    let mut args = std::env::args().skip(1);
    let builtin = args.next().expect("builtin tools dir");
    let data = args.next().expect("data tools dir");
    let r = quickbar_lib::core::seed_default_tools(
        std::path::Path::new(&builtin),
        std::path::Path::new(&data),
    )
    .expect("seed");
    println!(
        "created={:?}\nmigrated={:?}\ncopied={}\nskipped_existing={}\nskipped_user={}",
        r.created_dirs,
        r.migrated_dirs,
        r.copied_files.len(),
        r.skipped_existing,
        r.skipped_user
    );
}
