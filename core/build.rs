//! Build script for vibeviewer-core
//!
//! Links the native C++ renderer library when the `native-renderer` feature is enabled.

fn main() {
    // Only link native renderer when feature is enabled
    #[cfg(feature = "native-renderer")]
    {
        let renderer_build_dir = std::env::var("VIBEVIEWER_RENDERER_DIR")
            .unwrap_or_else(|_| {
                // Default to sibling directory
                let manifest_dir = std::env::var("CARGO_MANIFEST_DIR").unwrap();
                format!("{}/../../renderer/build", manifest_dir)
            });

        println!("cargo:rustc-link-search=native={}", renderer_build_dir);
        println!("cargo:rustc-link-lib=static=vibeviewer_renderer");

        // Link C++ standard library
        #[cfg(target_os = "macos")]
        {
            println!("cargo:rustc-link-lib=c++");
            println!("cargo:rustc-link-lib=framework=Metal");
            println!("cargo:rustc-link-lib=framework=MetalKit");
            println!("cargo:rustc-link-lib=framework=QuartzCore");
            println!("cargo:rustc-link-lib=framework=Cocoa");
        }

        #[cfg(target_os = "linux")]
        {
            println!("cargo:rustc-link-lib=stdc++");
        }

        #[cfg(target_os = "windows")]
        {
            println!("cargo:rustc-link-lib=d3d12");
            println!("cargo:rustc-link-lib=dxgi");
            println!("cargo:rustc-link-lib=dxguid");
        }

        // Link Diligent/Grenzwert libraries
        let grenzwert_libs = [
            "Grenzwert-Components",
            "Grenzwert-ApplicationBase",
            "Diligent-GraphicsTools",
            "Diligent-TextureLoader",
            "Diligent-Imgui",
            "Diligent-GraphicsEngine",
            "Diligent-GraphicsEngineNextGenBase",
            "Diligent-GraphicsAccessories",
            "Diligent-ShaderTools",
            "Diligent-HLSL2GLSLConverterLib",
            "Diligent-Common",
            "Diligent-BasicPlatform",
            "SPIRV-Tools-opt",
            "SPIRV-Tools-static",
            "SPIRV",
            "glslang",
            "spirv-cross-core",
            "png_static",
            "LibTiff",
            "LibJpeg",
            "ZLib",
            "xxhash",
        ];

        for lib in &grenzwert_libs {
            println!("cargo:rustc-link-lib=static={}", lib);
        }

        // Platform-specific graphics backend
        #[cfg(target_os = "macos")]
        {
            // Note: Metal support requires DiligentCorePro which is not available
            // Fall back to Vulkan via MoltenVK
            println!("cargo:rustc-link-lib=static=Diligent-GraphicsEngineVk-static");
            println!("cargo:rustc-link-lib=static=volk");
        }

        #[cfg(target_os = "linux")]
        {
            println!("cargo:rustc-link-lib=static=Diligent-GraphicsEngineVk-static");
            println!("cargo:rustc-link-lib=static=volk");
        }

        #[cfg(target_os = "windows")]
        {
            println!("cargo:rustc-link-lib=static=Diligent-GraphicsEngineD3D12-static");
            println!("cargo:rustc-link-lib=static=Diligent-GraphicsEngineVk-static");
            println!("cargo:rustc-link-lib=static=volk");
        }

        // Rerun if renderer library changes
        println!("cargo:rerun-if-changed={}/libvibeviewer_renderer.a", renderer_build_dir);
        println!("cargo:rerun-if-env-changed=VIBEVIEWER_RENDERER_DIR");
    }

    // Always rerun if build.rs changes
    println!("cargo:rerun-if-changed=build.rs");
}
