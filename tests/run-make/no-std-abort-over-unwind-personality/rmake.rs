// A `#![no_std]` executable built with `-C panic=abort` can link Rust crates that were built
// with `-C panic=unwind`, for example a prebuilt `core` and `alloc` that unwind. Their unwind
// tables name `rust_eh_personality`, and the program does not define it (only `std` does, and
// under `panic=abort` the `eh_personality` lang item is not required). Such a link used to fail
// with an undefined `rust_eh_personality` whenever a live function of those crates had a landing
// pad (for example `core::panicking::panic_nounwind_fmt`, reached from `alloc`'s default
// out-of-memory handler).
//
// rustc now puts a weak `rust_eh_personality` that traps into the program's allocator module in
// that case. This test checks that the definition is there when it is needed, and that it is not
// there when the program defines the lang item itself. A dependency built with `panic=abort` adds
// nothing: the outcome is the same as with no dependency at all (which itself depends on how the
// target's `core` was built, so the test compares the two instead of expecting none).

//@ only-unix
//@ ignore-wasm
//@ needs-unwind
// Reason: the program is "linked" with `true`; only rustc's own modules are looked at.

use run_make_support::{llvm_dis, rfs, rustc, shallow_find_files, target};

/// Builds `src` as a `panic=abort` executable against the `dep` in `deps`, keeps rustc's
/// bitcode, and returns the IR lines that define `rust_eh_personality`, one per module (the
/// final `.bc` of each; `no-opt`, `pre-lto` and `thin-lto-*` copies are skipped).
fn personality_definitions(src: &str, deps: &str, out: &str) -> Vec<String> {
    rfs::create_dir(out);
    rustc()
        .input(src)
        .target(target())
        .crate_type("bin")
        .panic("abort")
        .opt()
        .library_search_path(deps)
        .out_dir(out)
        .arg("-Csave-temps")
        .linker("true")
        .run();
    let modules = shallow_find_files(out, |path| {
        let name = path.file_name().unwrap().to_string_lossy();
        name.ends_with(".rcgu.bc")
            && !name.contains(".no-opt.")
            && !name.contains(".pre-lto.")
            && !name.contains(".thin-lto-")
    });
    assert!(!modules.is_empty(), "rustc kept no bitcode in {out}");
    let mut lines = Vec::new();
    for module in modules {
        let ir = llvm_dis().arg("-o").arg("-").input(&module).run().stdout_utf8();
        lines.extend(
            ir.lines()
                .filter(|line| {
                    line.starts_with("define ") && line.contains("@rust_eh_personality(")
                })
                .map(|line| format!("{}: {line}", module.display())),
        );
    }
    lines
}

fn main() {
    rfs::create_dir("unwind");
    rustc()
        .input("dep.rs")
        .target(target())
        .crate_type("rlib")
        .panic("unwind")
        .opt()
        .out_dir("unwind")
        .run();
    rfs::create_dir("abort");
    rustc()
        .input("dep.rs")
        .target(target())
        .crate_type("rlib")
        .panic("abort")
        .opt()
        .out_dir("abort")
        .run();

    // An unwinding dependency and no personality of its own: rustc supplies a weak one.
    let defs = personality_definitions("main.rs", "unwind", "main-unwind");
    assert!(!defs.is_empty(), "no rust_eh_personality defined:\n{defs:#?}");
    for def in &defs {
        assert!(def.contains(": define weak "), "expected a weak definition: {def}");
    }

    // The program defines the lang item: its own strong definition only, no weak one.
    let defs = personality_definitions("personality.rs", "unwind", "personality-unwind");
    assert!(!defs.is_empty(), "the program's rust_eh_personality is missing");
    for def in &defs {
        assert!(!def.contains(": define weak "), "unexpected weak definition: {def}");
    }

    // A dependency built with `panic=abort` changes nothing.
    let with_abort_dep = personality_definitions("main.rs", "abort", "main-abort");
    let alone = personality_definitions("alone.rs", "abort", "alone");
    assert_eq!(
        with_abort_dep.is_empty(),
        alone.is_empty(),
        "an abort dependency changed the outcome:\n{with_abort_dep:#?}\n{alone:#?}"
    );
}
