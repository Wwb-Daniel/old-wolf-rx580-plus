fn main() {
    // The D3D12 Agility SDK exports (src/agility.rs): D3D12 finds them on
    // the executable. Export them on both MSVC and GNU (MinGW/lld) targets.
    let target_env = std::env::var("CARGO_CFG_TARGET_ENV").unwrap_or_default();
    if target_env == "msvc" {
        println!("cargo:rustc-link-arg-bins=/EXPORT:D3D12SDKVersion,DATA");
        println!("cargo:rustc-link-arg-bins=/EXPORT:D3D12SDKPath,DATA");
    } else if target_env == "gnu" {
        let out_dir = std::path::PathBuf::from(std::env::var("OUT_DIR").expect("OUT_DIR"));
        let def_path = out_dir.join("d3d12_agility.def");
        std::fs::write(
            &def_path,
            "EXPORTS\n    D3D12SDKVersion DATA\n    D3D12SDKPath DATA\n",
        )
        .expect("write d3d12_agility.def");
        println!("cargo:rustc-link-arg-bins={}", def_path.display());
    }
}
