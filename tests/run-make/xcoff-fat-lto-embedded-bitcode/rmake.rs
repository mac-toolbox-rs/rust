// Fat LTO over an rlib whose objects carry their bitcode (-C embed-bitcode=yes, as a prebuilt
// sysroot's do) must find that bitcode on XCOFF targets too. rustc puts it in a global placed in
// ".ipa", but XCOFF has no sections of arbitrary names: LLVM makes it a csect called ".ipa"
// inside `.text` or `.data`. The bitcode reader looked only for a section of that name and
// failed with "Can't find section .ipa", so fat LTO over a prebuilt `core` failed on
// powerpc-apple-macos9 (and on AIX).

//@ needs-llvm-components: powerpc
//@ ignore-backends: gcc

use run_make_support::{rfs, rustc, rustc_minicore};

fn main() {
    for target in ["powerpc64-ibm-aix", "powerpc-apple-macos9"] {
        rfs::create_dir(target);
        rustc_minicore()
            .target(target)
            .panic("abort")
            .arg("-Cembed-bitcode=yes")
            .output(format!("{target}/libminicore.rlib"))
            .run();
        rustc()
            .input("dep.rs")
            .target(target)
            .edition("2024")
            .panic("abort")
            .arg("-Cembed-bitcode=yes")
            .library_search_path(target)
            .out_dir(target)
            .run();
        rustc()
            .input("lib.rs")
            .target(target)
            .edition("2024")
            .panic("abort")
            .arg("-Clto=fat")
            .library_search_path(target)
            .out_dir(target)
            .run();
    }
}
