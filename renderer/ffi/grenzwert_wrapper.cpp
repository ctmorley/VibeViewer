/**
 * Grenzwert Path Tracer Wrapper Implementation
 *
 * GPU-accelerated volume rendering using Diligent Engine and Grenzwert path tracer.
 * Falls back to CPU rendering when GPU is not available.
 */

#include "grenzwert_wrapper.hpp"
#include <cstring>
#include <cmath>
#include <algorithm>

#if defined(GRENZWERT_ENABLED) && defined(DILIGENT_ENABLED)

// Diligent Engine includes
#include "EngineFactory.h"
#include "RenderDevice.h"
#include "DeviceContext.h"
#include "RefCntAutoPtr.hpp"
#include "GraphicsTypesX.hpp"
#include "GraphicsAccessories.hpp"
#include "MapHelper.hpp"
#include "TextureUtilities.h"
#include "BasicMath.hpp"

#if PLATFORM_MACOS
#include "EngineFactoryVk.h"
#elif PLATFORM_WIN32
#include "EngineFactoryD3D12.h"
#include "EngineFactoryVk.h"
#elif PLATFORM_LINUX
#include "EngineFactoryVk.h"
#endif

using namespace Diligent;

namespace vibeviewer {

// GPU Implementation
struct GrenzwertRenderer::Impl {
    // Diligent Engine objects
    RefCntAutoPtr<IEngineFactory> pEngineFactory;
    RefCntAutoPtr<IRenderDevice> pDevice;
    RefCntAutoPtr<IDeviceContext> pContext;

    // Render targets
    RefCntAutoPtr<ITexture> pRenderTarget;
    RefCntAutoPtr<ITexture> pDepthBuffer;
    RefCntAutoPtr<ITexture> pStagingTexture;

    // Volume texture
    RefCntAutoPtr<ITexture> pVolumeTexture;

    // Transfer function LUT
    RefCntAutoPtr<ITexture> pTransferFunctionLUT;

    // Pipeline state
    RefCntAutoPtr<IPipelineState> pPathTracerPSO;
    RefCntAutoPtr<IShaderResourceBinding> pSRB;
    RefCntAutoPtr<IBuffer> pConstantBuffer;

    OrbitCamera camera;
    std::vector<TransferNode> transfer_function;
    uint32_t frame_number = 0;
    uint32_t width = 0;
    uint32_t height = 0;
    float window_center = 40.0f;
    float window_width = 400.0f;
    bool volume_loaded = false;
    VolumeDesc volume_desc{};
    std::vector<uint8_t> volume_data;

    // Crop region
    float crop_min[3] = {0.0f, 0.0f, 0.0f};
    float crop_max[3] = {1.0f, 1.0f, 1.0f};

    // CPU fallback buffer
    std::vector<uint8_t> render_buffer;
    bool gpu_initialized = false;

    // Constant buffer structure matching shader
    struct PathTracerConstants {
        float4x4 ViewProjectionMatrix;
        float4x4 InvViewProjectionMatrix;
        float4 CameraPosition;
        float4 VolumeSize;
        float4 WindowLevel; // x=center, y=width, z=min, w=max
        float4 CropMin;
        float4 CropMax;
        uint32_t FrameNumber;
        uint32_t MaxBounces;
        float Padding[2];
    };

    bool InitializeGPU(void* window_handle, uint32_t w, uint32_t h);
    void CreateRenderTargets(uint32_t w, uint32_t h);
    void CreatePipeline();
    void UploadVolumeToGPU();
    void UpdateTransferFunctionLUT();
    uint32_t RenderGPU(const RenderConfig& config);
    bool ReadPixelsGPU(void* buffer, uint32_t w, uint32_t h);

    // CPU fallback
    uint32_t RenderCPU(const RenderConfig& config);
    bool ReadPixelsCPU(void* buffer, uint32_t w, uint32_t h);
};

bool GrenzwertRenderer::Impl::InitializeGPU(void* window_handle, uint32_t w, uint32_t h) {
    // Create Vulkan engine (works on macOS via MoltenVK, Linux, and Windows)
#if PLATFORM_WIN32
    auto* pFactoryVk = GetEngineFactoryVk();
#else
    auto* pFactoryVk = GetEngineFactoryVk();
#endif

    if (!pFactoryVk) {
        return false;
    }

    pEngineFactory = pFactoryVk;

    EngineVkCreateInfo EngineCI;
    EngineCI.EnableValidation = false;
    EngineCI.Features.ComputeShaders = DEVICE_FEATURE_STATE_ENABLED;

    pFactoryVk->CreateDeviceAndContextsVk(EngineCI, &pDevice, &pContext);

    if (!pDevice || !pContext) {
        return false;
    }

    CreateRenderTargets(w, h);
    CreatePipeline();

    width = w;
    height = h;
    gpu_initialized = true;

    return true;
}

void GrenzwertRenderer::Impl::CreateRenderTargets(uint32_t w, uint32_t h) {
    if (!pDevice) return;

    // Create RGBA render target
    TextureDesc RTDesc;
    RTDesc.Name = "PathTracer_RenderTarget";
    RTDesc.Type = RESOURCE_DIM_TEX_2D;
    RTDesc.Width = w;
    RTDesc.Height = h;
    RTDesc.Format = TEX_FORMAT_RGBA8_UNORM;
    RTDesc.BindFlags = BIND_RENDER_TARGET | BIND_SHADER_RESOURCE;
    RTDesc.ClearValue.Format = TEX_FORMAT_RGBA8_UNORM;
    RTDesc.ClearValue.Color[0] = 0.0f;
    RTDesc.ClearValue.Color[1] = 0.0f;
    RTDesc.ClearValue.Color[2] = 0.0f;
    RTDesc.ClearValue.Color[3] = 1.0f;

    pDevice->CreateTexture(RTDesc, nullptr, &pRenderTarget);

    // Create staging texture for readback
    TextureDesc StagingDesc = RTDesc;
    StagingDesc.Name = "PathTracer_Staging";
    StagingDesc.BindFlags = BIND_NONE;
    StagingDesc.Usage = USAGE_STAGING;
    StagingDesc.CPUAccessFlags = CPU_ACCESS_READ;

    pDevice->CreateTexture(StagingDesc, nullptr, &pStagingTexture);
}

void GrenzwertRenderer::Impl::CreatePipeline() {
    if (!pDevice) return;

    // Create constant buffer
    BufferDesc CBDesc;
    CBDesc.Name = "PathTracer_Constants";
    CBDesc.Size = sizeof(PathTracerConstants);
    CBDesc.Usage = USAGE_DYNAMIC;
    CBDesc.BindFlags = BIND_UNIFORM_BUFFER;
    CBDesc.CPUAccessFlags = CPU_ACCESS_WRITE;

    pDevice->CreateBuffer(CBDesc, nullptr, &pConstantBuffer);

    // Create simple volume ray casting shader
    // For now, we'll use a compute shader approach
    ShaderCreateInfo ShaderCI;
    ShaderCI.SourceLanguage = SHADER_SOURCE_LANGUAGE_HLSL;
    ShaderCI.Desc.UseCombinedTextureSamplers = true;

    // Vertex shader for full-screen quad
    const char* VSSource = R"(
        struct VSInput {
            uint VertexID : SV_VertexID;
        };

        struct VSOutput {
            float4 Position : SV_Position;
            float2 TexCoord : TEXCOORD0;
        };

        VSOutput main(VSInput input) {
            VSOutput output;
            float2 texCoord = float2((input.VertexID << 1) & 2, input.VertexID & 2);
            output.Position = float4(texCoord * 2.0 - 1.0, 0.0, 1.0);
            output.TexCoord = float2(texCoord.x, 1.0 - texCoord.y);
            return output;
        }
    )";

    // Pixel shader for volume ray marching
    const char* PSSource = R"(
        cbuffer Constants {
            float4x4 ViewProjectionMatrix;
            float4x4 InvViewProjectionMatrix;
            float4 CameraPosition;
            float4 VolumeSize;
            float4 WindowLevel;
            float4 CropMin;
            float4 CropMax;
            uint FrameNumber;
            uint MaxBounces;
            float2 Padding;
        };

        Texture3D<float> g_VolumeTexture;
        Texture1D<float4> g_TransferFunction;
        SamplerState g_Sampler;

        struct PSInput {
            float4 Position : SV_Position;
            float2 TexCoord : TEXCOORD0;
        };

        float4 main(PSInput input) : SV_Target {
            // Ray setup
            float2 ndc = input.TexCoord * 2.0 - 1.0;
            ndc.y = -ndc.y;

            float4 nearPos = mul(InvViewProjectionMatrix, float4(ndc, 0.0, 1.0));
            float4 farPos = mul(InvViewProjectionMatrix, float4(ndc, 1.0, 1.0));
            nearPos /= nearPos.w;
            farPos /= farPos.w;

            float3 rayOrigin = nearPos.xyz;
            float3 rayDir = normalize(farPos.xyz - nearPos.xyz);

            // Volume bounds (normalized to [-0.5, 0.5])
            float3 boxMin = float3(-0.5, -0.5, -0.5);
            float3 boxMax = float3(0.5, 0.5, 0.5);

            // Ray-box intersection
            float3 tMin = (boxMin - rayOrigin) / rayDir;
            float3 tMax = (boxMax - rayOrigin) / rayDir;
            float3 t1 = min(tMin, tMax);
            float3 t2 = max(tMin, tMax);
            float tNear = max(max(t1.x, t1.y), t1.z);
            float tFar = min(min(t2.x, t2.y), t2.z);

            if (tNear > tFar || tFar < 0.0) {
                return float4(0.0, 0.0, 0.0, 1.0);
            }

            tNear = max(tNear, 0.0);

            // Ray marching with front-to-back compositing
            float3 accColor = float3(0.0, 0.0, 0.0);
            float accAlpha = 0.0;
            float stepSize = 0.5 / max(VolumeSize.x, max(VolumeSize.y, VolumeSize.z));

            for (float t = tNear; t < tFar && accAlpha < 0.95; t += stepSize) {
                float3 pos = rayOrigin + rayDir * t;

                // Convert to texture coordinates [0, 1]
                float3 texCoord = pos + 0.5;

                // Check crop bounds
                if (any(texCoord < CropMin.xyz) || any(texCoord > CropMax.xyz)) {
                    continue;
                }

                // Sample volume
                float intensity = g_VolumeTexture.SampleLevel(g_Sampler, texCoord, 0).r;

                // Apply window/level normalization
                float normalized = saturate((intensity - WindowLevel.z) / (WindowLevel.w - WindowLevel.z));

                // Sample transfer function
                float4 tfSample = g_TransferFunction.SampleLevel(g_Sampler, normalized, 0);
                float3 color = tfSample.rgb;
                float alpha = tfSample.a * stepSize * 50.0;

                // Front-to-back compositing
                float blend = alpha * (1.0 - accAlpha);
                accColor += color * blend;
                accAlpha += blend;
            }

            return float4(accColor, 1.0);
        }
    )";

    RefCntAutoPtr<IShader> pVS, pPS;

    ShaderCI.Desc.ShaderType = SHADER_TYPE_VERTEX;
    ShaderCI.Desc.Name = "PathTracer VS";
    ShaderCI.Source = VSSource;
    ShaderCI.EntryPoint = "main";
    pDevice->CreateShader(ShaderCI, &pVS);

    ShaderCI.Desc.ShaderType = SHADER_TYPE_PIXEL;
    ShaderCI.Desc.Name = "PathTracer PS";
    ShaderCI.Source = PSSource;
    pDevice->CreateShader(ShaderCI, &pPS);

    if (!pVS || !pPS) {
        return;
    }

    // Create pipeline state
    GraphicsPipelineStateCreateInfo PSOCreateInfo;
    PSOCreateInfo.PSODesc.Name = "PathTracer PSO";
    PSOCreateInfo.PSODesc.PipelineType = PIPELINE_TYPE_GRAPHICS;

    PSOCreateInfo.GraphicsPipeline.NumRenderTargets = 1;
    PSOCreateInfo.GraphicsPipeline.RTVFormats[0] = TEX_FORMAT_RGBA8_UNORM;
    PSOCreateInfo.GraphicsPipeline.PrimitiveTopology = PRIMITIVE_TOPOLOGY_TRIANGLE_LIST;
    PSOCreateInfo.GraphicsPipeline.RasterizerDesc.CullMode = CULL_MODE_NONE;
    PSOCreateInfo.GraphicsPipeline.DepthStencilDesc.DepthEnable = false;

    PSOCreateInfo.pVS = pVS;
    PSOCreateInfo.pPS = pPS;

    // Resource layout
    ShaderResourceVariableDesc Vars[] = {
        {SHADER_TYPE_PIXEL, "g_VolumeTexture", SHADER_RESOURCE_VARIABLE_TYPE_MUTABLE},
        {SHADER_TYPE_PIXEL, "g_TransferFunction", SHADER_RESOURCE_VARIABLE_TYPE_MUTABLE},
        {SHADER_TYPE_PIXEL, "Constants", SHADER_RESOURCE_VARIABLE_TYPE_STATIC},
    };
    PSOCreateInfo.PSODesc.ResourceLayout.Variables = Vars;
    PSOCreateInfo.PSODesc.ResourceLayout.NumVariables = _countof(Vars);

    SamplerDesc SamDesc;
    SamDesc.MinFilter = FILTER_TYPE_LINEAR;
    SamDesc.MagFilter = FILTER_TYPE_LINEAR;
    SamDesc.MipFilter = FILTER_TYPE_LINEAR;
    SamDesc.AddressU = TEXTURE_ADDRESS_CLAMP;
    SamDesc.AddressV = TEXTURE_ADDRESS_CLAMP;
    SamDesc.AddressW = TEXTURE_ADDRESS_CLAMP;

    ImmutableSamplerDesc ImtblSamplers[] = {
        {SHADER_TYPE_PIXEL, "g_Sampler", SamDesc}
    };
    PSOCreateInfo.PSODesc.ResourceLayout.ImmutableSamplers = ImtblSamplers;
    PSOCreateInfo.PSODesc.ResourceLayout.NumImmutableSamplers = _countof(ImtblSamplers);

    pDevice->CreateGraphicsPipelineState(PSOCreateInfo, &pPathTracerPSO);

    if (pPathTracerPSO) {
        pPathTracerPSO->GetStaticVariableByName(SHADER_TYPE_PIXEL, "Constants")->Set(pConstantBuffer);
        pPathTracerPSO->CreateShaderResourceBinding(&pSRB, true);
    }
}

void GrenzwertRenderer::Impl::UploadVolumeToGPU() {
    if (!pDevice || volume_data.empty()) return;

    TextureDesc VolDesc;
    VolDesc.Name = "Volume3D";
    VolDesc.Type = RESOURCE_DIM_TEX_3D;
    VolDesc.Width = volume_desc.width;
    VolDesc.Height = volume_desc.height;
    VolDesc.Depth = volume_desc.depth;
    VolDesc.MipLevels = 1;
    VolDesc.BindFlags = BIND_SHADER_RESOURCE;

    if (volume_desc.bits_per_voxel == 8) {
        VolDesc.Format = TEX_FORMAT_R8_UNORM;
    } else {
        VolDesc.Format = TEX_FORMAT_R16_UNORM;
    }

    TextureSubResData SubResData;
    SubResData.pData = volume_data.data();
    SubResData.Stride = volume_desc.width * (volume_desc.bits_per_voxel / 8);
    SubResData.DepthStride = SubResData.Stride * volume_desc.height;

    TextureData TexData;
    TexData.pSubResources = &SubResData;
    TexData.NumSubresources = 1;

    pDevice->CreateTexture(VolDesc, &TexData, &pVolumeTexture);

    if (pSRB && pVolumeTexture) {
        pSRB->GetVariableByName(SHADER_TYPE_PIXEL, "g_VolumeTexture")->Set(pVolumeTexture->GetDefaultView(TEXTURE_VIEW_SHADER_RESOURCE));
    }
}

void GrenzwertRenderer::Impl::UpdateTransferFunctionLUT() {
    if (!pDevice || transfer_function.empty()) return;

    // Create 1D texture with 256 samples
    const uint32_t LUT_SIZE = 256;
    std::vector<uint8_t> lutData(LUT_SIZE * 4);

    for (uint32_t i = 0; i < LUT_SIZE; i++) {
        float t = static_cast<float>(i) / (LUT_SIZE - 1);

        // Find the two nodes to interpolate between
        float3 diffuse = {0, 0, 0};
        float opacity = 0.0f;

        for (size_t j = 0; j + 1 < transfer_function.size(); j++) {
            const auto& n0 = transfer_function[j];
            const auto& n1 = transfer_function[j + 1];

            if (t >= n0.intensity && t <= n1.intensity) {
                float interp = (t - n0.intensity) / (n1.intensity - n0.intensity);
                diffuse[0] = n0.diffuse[0] * (1 - interp) + n1.diffuse[0] * interp;
                diffuse[1] = n0.diffuse[1] * (1 - interp) + n1.diffuse[1] * interp;
                diffuse[2] = n0.diffuse[2] * (1 - interp) + n1.diffuse[2] * interp;
                opacity = n0.opacity * (1 - interp) + n1.opacity * interp;
                break;
            }
        }

        lutData[i * 4 + 0] = static_cast<uint8_t>(diffuse[0] * 255);
        lutData[i * 4 + 1] = static_cast<uint8_t>(diffuse[1] * 255);
        lutData[i * 4 + 2] = static_cast<uint8_t>(diffuse[2] * 255);
        lutData[i * 4 + 3] = static_cast<uint8_t>(opacity * 255);
    }

    TextureDesc LUTDesc;
    LUTDesc.Name = "TransferFunctionLUT";
    LUTDesc.Type = RESOURCE_DIM_TEX_1D;
    LUTDesc.Width = LUT_SIZE;
    LUTDesc.Format = TEX_FORMAT_RGBA8_UNORM;
    LUTDesc.BindFlags = BIND_SHADER_RESOURCE;

    TextureSubResData SubResData;
    SubResData.pData = lutData.data();
    SubResData.Stride = LUT_SIZE * 4;

    TextureData TexData;
    TexData.pSubResources = &SubResData;
    TexData.NumSubresources = 1;

    pDevice->CreateTexture(LUTDesc, &TexData, &pTransferFunctionLUT);

    if (pSRB && pTransferFunctionLUT) {
        pSRB->GetVariableByName(SHADER_TYPE_PIXEL, "g_TransferFunction")->Set(pTransferFunctionLUT->GetDefaultView(TEXTURE_VIEW_SHADER_RESOURCE));
    }
}

uint32_t GrenzwertRenderer::Impl::RenderGPU(const RenderConfig& config) {
    if (!gpu_initialized || !pPathTracerPSO || !pSRB || !pVolumeTexture) {
        return RenderCPU(config);
    }

    // Resize if needed
    if (config.width != width || config.height != height) {
        width = config.width;
        height = config.height;
        CreateRenderTargets(width, height);
    }

    // Update constant buffer
    {
        MapHelper<PathTracerConstants> Constants(pContext, pConstantBuffer, MAP_WRITE, MAP_FLAG_DISCARD);

        // Build camera matrices
        float cos_yaw = std::cos(camera.yaw);
        float sin_yaw = std::sin(camera.yaw);
        float cos_pitch = std::cos(camera.pitch);
        float sin_pitch = std::sin(camera.pitch);

        float3 camPos = {
            camera.target[0] + camera.distance * cos_pitch * sin_yaw,
            camera.target[1] + camera.distance * sin_pitch,
            camera.target[2] + camera.distance * cos_pitch * cos_yaw
        };

        float3 forward = {
            -cos_pitch * sin_yaw,
            -sin_pitch,
            -cos_pitch * cos_yaw
        };
        float3 worldUp = {0, 1, 0};
        float3 right = normalize(cross(forward, worldUp));
        float3 up = cross(right, forward);

        // Build view matrix manually: R^T * T^-1
        float4x4 viewMatrix;
        viewMatrix._11 = right.x;  viewMatrix._12 = up.x;  viewMatrix._13 = -forward.x; viewMatrix._14 = 0;
        viewMatrix._21 = right.y;  viewMatrix._22 = up.y;  viewMatrix._23 = -forward.y; viewMatrix._24 = 0;
        viewMatrix._31 = right.z;  viewMatrix._32 = up.z;  viewMatrix._33 = -forward.z; viewMatrix._34 = 0;
        viewMatrix._41 = -dot(right, camPos);
        viewMatrix._42 = -dot(up, camPos);
        viewMatrix._43 = dot(forward, camPos);
        viewMatrix._44 = 1;

        float fov = PI_F / 4.0f;
        float aspectRatio = static_cast<float>(width) / height;
        float nearZ = 0.1f;
        float farZ = 100.0f;

        float4x4 projMatrix = float4x4::Projection(fov, aspectRatio, nearZ, farZ, false);

        Constants->ViewProjectionMatrix = viewMatrix * projMatrix;
        Constants->InvViewProjectionMatrix = (viewMatrix * projMatrix).Inverse();
        Constants->CameraPosition = float4(camPos, 1.0f);
        Constants->VolumeSize = float4(
            static_cast<float>(volume_desc.width),
            static_cast<float>(volume_desc.height),
            static_cast<float>(volume_desc.depth),
            0.0f
        );

        // Window/level to min/max
        float wlMin = window_center - window_width / 2.0f;
        float wlMax = window_center + window_width / 2.0f;
        Constants->WindowLevel = float4(window_center, window_width, wlMin / 65535.0f, wlMax / 65535.0f);
        Constants->CropMin = float4(crop_min[0], crop_min[1], crop_min[2], 0.0f);
        Constants->CropMax = float4(crop_max[0], crop_max[1], crop_max[2], 0.0f);
        Constants->FrameNumber = frame_number;
        Constants->MaxBounces = config.max_bounces;
    }

    // Set render target
    ITextureView* pRTV = pRenderTarget->GetDefaultView(TEXTURE_VIEW_RENDER_TARGET);
    pContext->SetRenderTargets(1, &pRTV, nullptr, RESOURCE_STATE_TRANSITION_MODE_TRANSITION);

    // Clear
    float ClearColor[] = {0, 0, 0, 1};
    pContext->ClearRenderTarget(pRTV, ClearColor, RESOURCE_STATE_TRANSITION_MODE_TRANSITION);

    // Set pipeline and draw
    pContext->SetPipelineState(pPathTracerPSO);
    pContext->CommitShaderResources(pSRB, RESOURCE_STATE_TRANSITION_MODE_TRANSITION);

    DrawAttribs drawAttrs;
    drawAttrs.NumVertices = 3;
    pContext->Draw(drawAttrs);

    frame_number++;
    return frame_number;
}

bool GrenzwertRenderer::Impl::ReadPixelsGPU(void* buffer, uint32_t w, uint32_t h) {
    if (!gpu_initialized || !pRenderTarget || !pStagingTexture) {
        return ReadPixelsCPU(buffer, w, h);
    }

    // Copy render target to staging
    CopyTextureAttribs CopyAttribs;
    CopyAttribs.pSrcTexture = pRenderTarget;
    CopyAttribs.pDstTexture = pStagingTexture;
    pContext->CopyTexture(CopyAttribs);

    // Wait for GPU
    pContext->WaitForIdle();

    // Map and read
    MappedTextureSubresource MappedData;
    pContext->MapTextureSubresource(pStagingTexture, 0, 0, MAP_READ, MAP_FLAG_DO_NOT_WAIT, nullptr, MappedData);

    if (MappedData.pData) {
        // Copy row by row (handle stride)
        uint8_t* dst = static_cast<uint8_t*>(buffer);
        const uint8_t* src = static_cast<const uint8_t*>(MappedData.pData);
        for (uint32_t y = 0; y < h; y++) {
            std::memcpy(dst + y * w * 4, src + y * MappedData.Stride, w * 4);
        }
        pContext->UnmapTextureSubresource(pStagingTexture, 0, 0);
        return true;
    }

    return false;
}

// CPU fallback implementation (same as before)
uint32_t GrenzwertRenderer::Impl::RenderCPU(const RenderConfig& config) {
    if (volume_data.empty()) {
        return 0;
    }

    const uint32_t w = config.width;
    const uint32_t h = config.height;

    if (render_buffer.size() != w * h * 4) {
        render_buffer.resize(w * h * 4, 0);
    }

    // Camera setup
    float cos_yaw = std::cos(camera.yaw);
    float sin_yaw = std::sin(camera.yaw);
    float cos_pitch = std::cos(camera.pitch);
    float sin_pitch = std::sin(camera.pitch);

    float cam_x = camera.target[0] + camera.distance * cos_pitch * sin_yaw;
    float cam_y = camera.target[1] + camera.distance * sin_pitch;
    float cam_z = camera.target[2] + camera.distance * cos_pitch * cos_yaw;

    float forward[3] = {-cos_pitch * sin_yaw, -sin_pitch, -cos_pitch * cos_yaw};
    float right[3] = {cos_yaw, 0.0f, -sin_yaw};
    float up[3] = {sin_pitch * sin_yaw, cos_pitch, sin_pitch * cos_yaw};

    float vol_w = static_cast<float>(volume_desc.width);
    float vol_h = static_cast<float>(volume_desc.height);
    float vol_d = static_cast<float>(volume_desc.depth);
    float max_dim = std::max({vol_w, vol_h, vol_d});

    const uint8_t* vol_data = volume_data.data();
    uint32_t bytes_per_voxel = volume_desc.bits_per_voxel / 8;

    float fov = 3.14159f / 4.0f;
    float aspect = static_cast<float>(w) / static_cast<float>(h);
    float tan_half_fov = std::tan(fov / 2.0f);

    #pragma omp parallel for schedule(dynamic, 16)
    for (uint32_t py = 0; py < h; py++) {
        for (uint32_t px = 0; px < w; px++) {
            float ndc_x = (static_cast<float>(px) + 0.5f) / w * 2.0f - 1.0f;
            float ndc_y = 1.0f - (static_cast<float>(py) + 0.5f) / h * 2.0f;

            float ray_dir[3] = {
                forward[0] + right[0] * ndc_x * aspect * tan_half_fov + up[0] * ndc_y * tan_half_fov,
                forward[1] + right[1] * ndc_x * aspect * tan_half_fov + up[1] * ndc_y * tan_half_fov,
                forward[2] + right[2] * ndc_x * aspect * tan_half_fov + up[2] * ndc_y * tan_half_fov
            };

            float ray_len = std::sqrt(ray_dir[0]*ray_dir[0] + ray_dir[1]*ray_dir[1] + ray_dir[2]*ray_dir[2]);
            ray_dir[0] /= ray_len;
            ray_dir[1] /= ray_len;
            ray_dir[2] /= ray_len;

            float accum_color[3] = {0.0f, 0.0f, 0.0f};
            float accum_opacity = 0.0f;
            float step_size = 0.5f;
            int max_steps = static_cast<int>(max_dim * 3.0f / step_size);

            for (int step = 0; step < max_steps && accum_opacity < 0.95f; step++) {
                float t = static_cast<float>(step) * step_size;
                float pos[3] = {
                    cam_x + ray_dir[0] * t,
                    cam_y + ray_dir[1] * t,
                    cam_z + ray_dir[2] * t
                };

                int vx = static_cast<int>((pos[0] + 0.5f) * max_dim);
                int vy = static_cast<int>((pos[1] + 0.5f) * max_dim);
                int vz = static_cast<int>((pos[2] + 0.5f) * max_dim);

                if (vx >= 0 && vx < static_cast<int>(vol_w) &&
                    vy >= 0 && vy < static_cast<int>(vol_h) &&
                    vz >= 0 && vz < static_cast<int>(vol_d)) {

                    size_t idx = (static_cast<size_t>(vz) * vol_h + vy) * vol_w + vx;
                    float sample = 0.0f;

                    if (bytes_per_voxel == 1) {
                        sample = vol_data[idx] / 255.0f;
                    } else if (bytes_per_voxel == 2) {
                        uint16_t val = reinterpret_cast<const uint16_t*>(vol_data)[idx];
                        sample = val / 65535.0f;
                    }

                    float tf_opacity = sample * 0.5f * step_size * 0.1f;
                    float tf_color[3] = {sample, sample, sample};

                    for (size_t i = 0; i + 1 < transfer_function.size(); i++) {
                        const auto& n0 = transfer_function[i];
                        const auto& n1 = transfer_function[i + 1];
                        if (sample >= n0.intensity && sample <= n1.intensity) {
                            float t_tf = (sample - n0.intensity) / (n1.intensity - n0.intensity);
                            tf_color[0] = n0.diffuse[0] * (1-t_tf) + n1.diffuse[0] * t_tf;
                            tf_color[1] = n0.diffuse[1] * (1-t_tf) + n1.diffuse[1] * t_tf;
                            tf_color[2] = n0.diffuse[2] * (1-t_tf) + n1.diffuse[2] * t_tf;
                            tf_opacity = (n0.opacity * (1-t_tf) + n1.opacity * t_tf) * step_size * 0.1f;
                            break;
                        }
                    }

                    float blend = tf_opacity * (1.0f - accum_opacity);
                    accum_color[0] += tf_color[0] * blend;
                    accum_color[1] += tf_color[1] * blend;
                    accum_color[2] += tf_color[2] * blend;
                    accum_opacity += blend;
                }
            }

            size_t pixel_idx = (py * w + px) * 4;
            render_buffer[pixel_idx + 0] = static_cast<uint8_t>(std::min(accum_color[0] * 255.0f, 255.0f));
            render_buffer[pixel_idx + 1] = static_cast<uint8_t>(std::min(accum_color[1] * 255.0f, 255.0f));
            render_buffer[pixel_idx + 2] = static_cast<uint8_t>(std::min(accum_color[2] * 255.0f, 255.0f));
            render_buffer[pixel_idx + 3] = 255;
        }
    }

    frame_number++;
    return frame_number;
}

bool GrenzwertRenderer::Impl::ReadPixelsCPU(void* buffer, uint32_t w, uint32_t h) {
    if (render_buffer.size() != w * h * 4) {
        return false;
    }
    std::memcpy(buffer, render_buffer.data(), w * h * 4);
    return true;
}

// Public interface implementation
GrenzwertRenderer::GrenzwertRenderer() : m_impl(std::make_unique<Impl>()) {
    m_impl->transfer_function = {
        {0.0f, {0,0,0}, {0.04f,0.04f,0.04f}, 1.0f, 0.0f},
        {0.3f, {0.5f,0.3f,0.2f}, {0.04f,0.04f,0.04f}, 0.8f, 0.1f},
        {0.5f, {1.0f,0.8f,0.6f}, {0.1f,0.1f,0.1f}, 0.5f, 0.3f},
        {0.8f, {1.0f,1.0f,1.0f}, {0.2f,0.2f,0.2f}, 0.3f, 0.8f},
        {1.0f, {1.0f,1.0f,1.0f}, {0.3f,0.3f,0.3f}, 0.2f, 1.0f},
    };
}

GrenzwertRenderer::~GrenzwertRenderer() {
    Shutdown();
}

bool GrenzwertRenderer::Initialize(void* window_handle, uint32_t width, uint32_t height) {
    if (m_initialized) {
        SetError("Already initialized");
        return false;
    }

    m_impl->width = width;
    m_impl->height = height;
    m_impl->render_buffer.resize(width * height * 4, 0);

    // Try GPU initialization
    if (m_impl->InitializeGPU(window_handle, width, height)) {
        m_initialized = true;
        return true;
    }

    // Fall back to CPU mode
    m_initialized = true;
    return true;
}

void GrenzwertRenderer::Shutdown() {
    m_initialized = false;
    m_impl->gpu_initialized = false;
    m_impl->pPathTracerPSO.Release();
    m_impl->pSRB.Release();
    m_impl->pConstantBuffer.Release();
    m_impl->pVolumeTexture.Release();
    m_impl->pTransferFunctionLUT.Release();
    m_impl->pRenderTarget.Release();
    m_impl->pStagingTexture.Release();
    m_impl->pContext.Release();
    m_impl->pDevice.Release();
    m_impl->pEngineFactory.Release();
    m_impl->render_buffer.clear();
}

bool GrenzwertRenderer::Resize(uint32_t width, uint32_t height) {
    if (!m_initialized) return false;
    m_impl->width = width;
    m_impl->height = height;
    m_impl->render_buffer.resize(width * height * 4, 0);
    if (m_impl->gpu_initialized) {
        m_impl->CreateRenderTargets(width, height);
    }
    ResetAccumulation();
    return true;
}

bool GrenzwertRenderer::LoadVolume(const VolumeDesc& desc, const void* data, size_t data_size) {
    if (!m_initialized) {
        SetError("Renderer not initialized");
        return false;
    }

    m_impl->volume_desc = desc;
    m_impl->volume_data.resize(data_size);
    std::memcpy(m_impl->volume_data.data(), data, data_size);
    m_impl->volume_loaded = true;

    if (m_impl->gpu_initialized) {
        m_impl->UploadVolumeToGPU();
        m_impl->UpdateTransferFunctionLUT();
    }

    ResetAccumulation();
    return true;
}

void GrenzwertRenderer::UnloadVolume() {
    m_impl->volume_data.clear();
    m_impl->volume_loaded = false;
    m_impl->pVolumeTexture.Release();
}

void GrenzwertRenderer::SetCamera(const OrbitCamera& camera) {
    m_impl->camera = camera;
    ResetAccumulation();
}

OrbitCamera GrenzwertRenderer::GetCamera() const {
    return m_impl->camera;
}

void GrenzwertRenderer::SetTransferFunction(const std::vector<TransferNode>& nodes) {
    m_impl->transfer_function = nodes;
    if (m_impl->gpu_initialized) {
        m_impl->UpdateTransferFunctionLUT();
    }
    ResetAccumulation();
}

void GrenzwertRenderer::SetWindowLevel(float center, float width) {
    m_impl->window_center = center;
    m_impl->window_width = width;
    ResetAccumulation();
}

void GrenzwertRenderer::SetCropRegion(float min[3], float max[3]) {
    for (int i = 0; i < 3; i++) {
        m_impl->crop_min[i] = min[i];
        m_impl->crop_max[i] = max[i];
    }
    ResetAccumulation();
}

uint32_t GrenzwertRenderer::Render(const RenderConfig& config) {
    if (!m_initialized || !m_impl->volume_loaded) {
        return 0;
    }

    if (m_impl->gpu_initialized) {
        return m_impl->RenderGPU(config);
    } else {
        return m_impl->RenderCPU(config);
    }
}

void GrenzwertRenderer::Present() {
    // No-op for offscreen rendering
}

bool GrenzwertRenderer::ReadPixels(void* buffer, uint32_t width, uint32_t height) {
    if (!m_initialized) return false;

    if (m_impl->gpu_initialized) {
        return m_impl->ReadPixelsGPU(buffer, width, height);
    } else {
        return m_impl->ReadPixelsCPU(buffer, width, height);
    }
}

uint32_t GrenzwertRenderer::GetFrameNumber() const {
    return m_impl->frame_number;
}

void GrenzwertRenderer::ResetAccumulation() {
    m_impl->frame_number = 0;
}

void GrenzwertRenderer::SetError(const char* msg) {
    m_last_error = msg ? msg : "";
}

} // namespace vibeviewer

#else // CPU-only fallback when Diligent is not available

namespace vibeviewer {

struct GrenzwertRenderer::Impl {
    OrbitCamera camera;
    std::vector<TransferNode> transfer_function;
    uint32_t frame_number = 0;
    uint32_t width = 0;
    uint32_t height = 0;
    float window_center = 40.0f;
    float window_width = 400.0f;
    bool volume_loaded = false;
    VolumeDesc volume_desc{};
    std::vector<uint8_t> volume_data;
    float crop_min[3] = {0.0f, 0.0f, 0.0f};
    float crop_max[3] = {1.0f, 1.0f, 1.0f};
    std::vector<uint8_t> render_buffer;
};

GrenzwertRenderer::GrenzwertRenderer() : m_impl(std::make_unique<Impl>()) {
    m_impl->transfer_function = {
        {0.0f, {0,0,0}, {0.04f,0.04f,0.04f}, 1.0f, 0.0f},
        {0.3f, {0.5f,0.3f,0.2f}, {0.04f,0.04f,0.04f}, 0.8f, 0.1f},
        {0.5f, {1.0f,0.8f,0.6f}, {0.1f,0.1f,0.1f}, 0.5f, 0.3f},
        {0.8f, {1.0f,1.0f,1.0f}, {0.2f,0.2f,0.2f}, 0.3f, 0.8f},
        {1.0f, {1.0f,1.0f,1.0f}, {0.3f,0.3f,0.3f}, 0.2f, 1.0f},
    };
}

GrenzwertRenderer::~GrenzwertRenderer() { Shutdown(); }

bool GrenzwertRenderer::Initialize(void* window_handle, uint32_t width, uint32_t height) {
    if (m_initialized) { SetError("Already initialized"); return false; }
    m_impl->width = width;
    m_impl->height = height;
    m_impl->render_buffer.resize(width * height * 4, 0);
    m_initialized = true;
    return true;
}

void GrenzwertRenderer::Shutdown() {
    m_initialized = false;
    m_impl->render_buffer.clear();
}

bool GrenzwertRenderer::Resize(uint32_t width, uint32_t height) {
    if (!m_initialized) return false;
    m_impl->width = width;
    m_impl->height = height;
    m_impl->render_buffer.resize(width * height * 4, 0);
    ResetAccumulation();
    return true;
}

bool GrenzwertRenderer::LoadVolume(const VolumeDesc& desc, const void* data, size_t data_size) {
    if (!m_initialized) { SetError("Renderer not initialized"); return false; }
    m_impl->volume_desc = desc;
    m_impl->volume_data.resize(data_size);
    std::memcpy(m_impl->volume_data.data(), data, data_size);
    m_impl->volume_loaded = true;
    ResetAccumulation();
    return true;
}

void GrenzwertRenderer::UnloadVolume() {
    m_impl->volume_data.clear();
    m_impl->volume_loaded = false;
}

void GrenzwertRenderer::SetCamera(const OrbitCamera& camera) { m_impl->camera = camera; ResetAccumulation(); }
OrbitCamera GrenzwertRenderer::GetCamera() const { return m_impl->camera; }
void GrenzwertRenderer::SetTransferFunction(const std::vector<TransferNode>& nodes) { m_impl->transfer_function = nodes; ResetAccumulation(); }
void GrenzwertRenderer::SetWindowLevel(float center, float width) { m_impl->window_center = center; m_impl->window_width = width; ResetAccumulation(); }
void GrenzwertRenderer::SetCropRegion(float min[3], float max[3]) { for (int i = 0; i < 3; i++) { m_impl->crop_min[i] = min[i]; m_impl->crop_max[i] = max[i]; } ResetAccumulation(); }

uint32_t GrenzwertRenderer::Render(const RenderConfig& config) {
    if (!m_initialized || !m_impl->volume_loaded) return 0;

    // CPU ray marching (same as before - abbreviated for space)
    const auto& cam = m_impl->camera;
    const uint32_t w = config.width;
    const uint32_t h = config.height;
    if (m_impl->render_buffer.size() != w * h * 4) m_impl->render_buffer.resize(w * h * 4, 0);

    float cos_yaw = std::cos(cam.yaw), sin_yaw = std::sin(cam.yaw);
    float cos_pitch = std::cos(cam.pitch), sin_pitch = std::sin(cam.pitch);
    float cam_x = cam.target[0] + cam.distance * cos_pitch * sin_yaw;
    float cam_y = cam.target[1] + cam.distance * sin_pitch;
    float cam_z = cam.target[2] + cam.distance * cos_pitch * cos_yaw;
    float forward[3] = {-cos_pitch * sin_yaw, -sin_pitch, -cos_pitch * cos_yaw};
    float right[3] = {cos_yaw, 0.0f, -sin_yaw};
    float up[3] = {sin_pitch * sin_yaw, cos_pitch, sin_pitch * cos_yaw};

    float vol_w = static_cast<float>(m_impl->volume_desc.width);
    float vol_h = static_cast<float>(m_impl->volume_desc.height);
    float vol_d = static_cast<float>(m_impl->volume_desc.depth);
    float max_dim = std::max({vol_w, vol_h, vol_d});
    const uint8_t* vol_data = m_impl->volume_data.data();
    uint32_t bytes_per_voxel = m_impl->volume_desc.bits_per_voxel / 8;
    float fov = 3.14159f / 4.0f, aspect = static_cast<float>(w) / h, tan_half_fov = std::tan(fov / 2.0f);

    for (uint32_t py = 0; py < h; py++) {
        for (uint32_t px = 0; px < w; px++) {
            float ndc_x = (static_cast<float>(px) + 0.5f) / w * 2.0f - 1.0f;
            float ndc_y = 1.0f - (static_cast<float>(py) + 0.5f) / h * 2.0f;
            float ray_dir[3] = {
                forward[0] + right[0] * ndc_x * aspect * tan_half_fov + up[0] * ndc_y * tan_half_fov,
                forward[1] + right[1] * ndc_x * aspect * tan_half_fov + up[1] * ndc_y * tan_half_fov,
                forward[2] + right[2] * ndc_x * aspect * tan_half_fov + up[2] * ndc_y * tan_half_fov
            };
            float ray_len = std::sqrt(ray_dir[0]*ray_dir[0] + ray_dir[1]*ray_dir[1] + ray_dir[2]*ray_dir[2]);
            ray_dir[0] /= ray_len; ray_dir[1] /= ray_len; ray_dir[2] /= ray_len;

            float accum_color[3] = {0,0,0}, accum_opacity = 0.0f, step_size = 0.5f;
            int max_steps = static_cast<int>(max_dim * 3.0f / step_size);
            for (int step = 0; step < max_steps && accum_opacity < 0.95f; step++) {
                float t = step * step_size;
                float pos[3] = {cam_x + ray_dir[0]*t, cam_y + ray_dir[1]*t, cam_z + ray_dir[2]*t};
                int vx = static_cast<int>((pos[0]+0.5f)*max_dim), vy = static_cast<int>((pos[1]+0.5f)*max_dim), vz = static_cast<int>((pos[2]+0.5f)*max_dim);
                if (vx >= 0 && vx < (int)vol_w && vy >= 0 && vy < (int)vol_h && vz >= 0 && vz < (int)vol_d) {
                    size_t idx = (static_cast<size_t>(vz) * vol_h + vy) * vol_w + vx;
                    float sample = (bytes_per_voxel == 1) ? vol_data[idx]/255.0f : reinterpret_cast<const uint16_t*>(vol_data)[idx]/65535.0f;
                    float tf_opacity = sample * 0.5f * step_size * 0.1f;
                    float tf_color[3] = {sample, sample, sample};
                    for (size_t i = 0; i + 1 < m_impl->transfer_function.size(); i++) {
                        const auto& n0 = m_impl->transfer_function[i], &n1 = m_impl->transfer_function[i+1];
                        if (sample >= n0.intensity && sample <= n1.intensity) {
                            float t_tf = (sample - n0.intensity) / (n1.intensity - n0.intensity);
                            tf_color[0] = n0.diffuse[0]*(1-t_tf) + n1.diffuse[0]*t_tf;
                            tf_color[1] = n0.diffuse[1]*(1-t_tf) + n1.diffuse[1]*t_tf;
                            tf_color[2] = n0.diffuse[2]*(1-t_tf) + n1.diffuse[2]*t_tf;
                            tf_opacity = (n0.opacity*(1-t_tf) + n1.opacity*t_tf) * step_size * 0.1f;
                            break;
                        }
                    }
                    float blend = tf_opacity * (1.0f - accum_opacity);
                    accum_color[0] += tf_color[0]*blend; accum_color[1] += tf_color[1]*blend; accum_color[2] += tf_color[2]*blend;
                    accum_opacity += blend;
                }
            }
            size_t pixel_idx = (py * w + px) * 4;
            m_impl->render_buffer[pixel_idx+0] = static_cast<uint8_t>(std::min(accum_color[0]*255.0f, 255.0f));
            m_impl->render_buffer[pixel_idx+1] = static_cast<uint8_t>(std::min(accum_color[1]*255.0f, 255.0f));
            m_impl->render_buffer[pixel_idx+2] = static_cast<uint8_t>(std::min(accum_color[2]*255.0f, 255.0f));
            m_impl->render_buffer[pixel_idx+3] = 255;
        }
    }
    m_impl->frame_number++;
    return m_impl->frame_number;
}

void GrenzwertRenderer::Present() {}
bool GrenzwertRenderer::ReadPixels(void* buffer, uint32_t width, uint32_t height) {
    if (!m_initialized || m_impl->render_buffer.size() != width * height * 4) return false;
    std::memcpy(buffer, m_impl->render_buffer.data(), width * height * 4);
    return true;
}
uint32_t GrenzwertRenderer::GetFrameNumber() const { return m_impl->frame_number; }
void GrenzwertRenderer::ResetAccumulation() { m_impl->frame_number = 0; }
void GrenzwertRenderer::SetError(const char* msg) { m_last_error = msg ? msg : ""; }

} // namespace vibeviewer

#endif // GRENZWERT_ENABLED && DILIGENT_ENABLED
