fn main() {
    println!("cargo::rustc-check-cfg=cfg(kani)");
    println!("cargo::rustc-check-cfg=cfg(miri)");
    println!("cargo::rerun-if-changed=build.rs");

    #[cfg(feature = "python")]
    pyo3_build_config::use_pyo3_cfgs();

    #[cfg(feature = "extension-module")]
    pyo3_build_config::add_extension_module_link_args();
}
