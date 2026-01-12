cmake_minimum_required(VERSION 3.20)

project(VibeViewerRenderer VERSION 0.1.0 LANGUAGES CXX)

set(CMAKE_CXX_STANDARD 20)
set(CMAKE_CXX_STANDARD_REQUIRED ON)
set(CMAKE_EXPORT_COMPILE_COMMANDS ON)

# Option to build as static or shared library
option(VIBEVIEWER_BUILD_SHARED "Build as shared library" OFF)

# Grenzwert integration
set(GRENZWERT_DIR "${CMAKE_CURRENT_SOURCE_DIR}/grenzwert" CACHE PATH "Path to Grenzwert")

if(EXISTS "${GRENZWERT_DIR}/CMakeLists.txt")
    message(STATUS "Found Grenzwert at: ${GRENZWERT_DIR}")

    # Check if Diligent submodules are initialized
    if(EXISTS "${GRENZWERT_DIR}/ThirdParty/DiligentCore/CMakeLists.txt")
        message(STATUS "Diligent Engine found, enabling full GPU rendering")

        # Add Grenzwert subdirectory
        add_subdirectory(${GRENZWERT_DIR} grenzwert_build EXCLUDE_FROM_ALL)

        set(GRENZWERT_AVAILABLE TRUE)
        set(DILIGENT_AVAILABLE TRUE)
    else()
        message(STATUS "Diligent submodules not initialized - run: git submodule update --init --recursive")
        set(GRENZWERT_AVAILABLE TRUE)
        set(DILIGENT_AVAILABLE FALSE)
    endif()
else()
    message(STATUS "Grenzwert not found at ${GRENZWERT_DIR}, building stub renderer")
    set(GRENZWERT_AVAILABLE FALSE)
    set(DILIGENT_AVAILABLE FALSE)
endif()

# FFI interface library
set(FFI_SOURCES
    ffi/renderer_api.cpp
    ffi/grenzwert_wrapper.cpp
)

set(FFI_HEADERS
    ffi/renderer_api.h
    ffi/grenzwert_wrapper.hpp
)

if(VIBEVIEWER_BUILD_SHARED)
    add_library(vibeviewer_renderer SHARED ${FFI_SOURCES} ${FFI_HEADERS})
    target_compile_definitions(vibeviewer_renderer PRIVATE VIBEVIEWER_RENDERER_EXPORTS)
else()
    add_library(vibeviewer_renderer STATIC ${FFI_SOURCES} ${FFI_HEADERS})
endif()

target_include_directories(vibeviewer_renderer
    PUBLIC
        ${CMAKE_CURRENT_SOURCE_DIR}/ffi
)

# Link Grenzwert if available
if(GRENZWERT_AVAILABLE AND DILIGENT_AVAILABLE)
    target_compile_definitions(vibeviewer_renderer PRIVATE
        GRENZWERT_ENABLED=1
        DILIGENT_ENABLED=1
    )

    # Include Grenzwert and Diligent headers
    target_include_directories(vibeviewer_renderer PRIVATE
        ${GRENZWERT_DIR}/ApplicationBase/include
        ${GRENZWERT_DIR}/Components/interface
        ${GRENZWERT_DIR}/Applications/GroundTruthPathTracer/src
        ${GRENZWERT_DIR}/ThirdParty/DiligentCore/Common/interface
        ${GRENZWERT_DIR}/ThirdParty/DiligentCore/Graphics/GraphicsEngine/interface
        ${GRENZWERT_DIR}/ThirdParty/DiligentCore/Graphics/GraphicsEngineVulkan/interface
        ${GRENZWERT_DIR}/ThirdParty/DiligentCore/Graphics/GraphicsAccessories/interface
        ${GRENZWERT_DIR}/ThirdParty/DiligentCore/Graphics/GraphicsTools/interface
        ${GRENZWERT_DIR}/ThirdParty/DiligentCore/Platforms/interface
        ${GRENZWERT_DIR}/ThirdParty/DiligentCore/Primitives/interface
        ${GRENZWERT_DIR}/ThirdParty/DiligentTools/TextureLoader/interface
    )

    # Platform-specific includes
    if(APPLE)
        target_include_directories(vibeviewer_renderer PRIVATE
            ${GRENZWERT_DIR}/ThirdParty/DiligentCore/Graphics/GraphicsEngineMetal/interface
            ${GRENZWERT_DIR}/ThirdParty/DiligentCore/Platforms/Apple/interface
        )
        target_compile_definitions(vibeviewer_renderer PRIVATE PLATFORM_MACOS=1)
    elseif(WIN32)
        target_include_directories(vibeviewer_renderer PRIVATE
            ${GRENZWERT_DIR}/ThirdParty/DiligentCore/Graphics/GraphicsEngineD3D12/interface
            ${GRENZWERT_DIR}/ThirdParty/DiligentCore/Platforms/Win32/interface
        )
        target_compile_definitions(vibeviewer_renderer PRIVATE PLATFORM_WIN32=1)
    else()
        target_include_directories(vibeviewer_renderer PRIVATE
            ${GRENZWERT_DIR}/ThirdParty/DiligentCore/Platforms/Linux/interface
        )
        target_compile_definitions(vibeviewer_renderer PRIVATE PLATFORM_LINUX=1)
    endif()

    # Link Grenzwert components
    if(TARGET Grenzwert-Components)
        target_link_libraries(vibeviewer_renderer PRIVATE
            Grenzwert-Components
        )
    endif()

    if(TARGET Grenzwert-ApplicationBase)
        target_link_libraries(vibeviewer_renderer PRIVATE
            Grenzwert-ApplicationBase
        )
    endif()

    # Link Diligent libraries
    if(TARGET Diligent-GraphicsTools)
        target_link_libraries(vibeviewer_renderer PRIVATE
            Diligent-GraphicsTools
        )
    endif()

    if(APPLE)
        if(TARGET Diligent-GraphicsEngineMetal-static)
            target_link_libraries(vibeviewer_renderer PRIVATE
                Diligent-GraphicsEngineMetal-static
            )
        endif()
    elseif(WIN32)
        if(TARGET Diligent-GraphicsEngineD3D12-static)
            target_link_libraries(vibeviewer_renderer PRIVATE
                Diligent-GraphicsEngineD3D12-static
            )
        endif()
        if(TARGET Diligent-GraphicsEngineVk-static)
            target_link_libraries(vibeviewer_renderer PRIVATE
                Diligent-GraphicsEngineVk-static
            )
        endif()
    else()
        if(TARGET Diligent-GraphicsEngineVk-static)
            target_link_libraries(vibeviewer_renderer PRIVATE
                Diligent-GraphicsEngineVk-static
            )
        endif()
    endif()
else()
    message(STATUS "Building stub renderer (no GPU support)")
endif()

# Platform-specific link libraries
if(APPLE)
    target_link_libraries(vibeviewer_renderer PRIVATE
        "-framework Metal"
        "-framework MetalKit"
        "-framework QuartzCore"
        "-framework Cocoa"
    )
elseif(WIN32)
    target_link_libraries(vibeviewer_renderer PRIVATE
        d3d12
        dxgi
        dxguid
    )
endif()

# Install rules
install(TARGETS vibeviewer_renderer
    LIBRARY DESTINATION lib
    ARCHIVE DESTINATION lib
    RUNTIME DESTINATION bin
)

install(FILES ${FFI_HEADERS} DESTINATION include/vibeviewer)

# Export compile commands for IDE integration
set(CMAKE_EXPORT_COMPILE_COMMANDS ON)
