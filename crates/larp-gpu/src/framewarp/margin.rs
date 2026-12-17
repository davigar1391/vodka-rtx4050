//! Optional mirrored borders for Latewarp. Adapted from tomk134's vodka-fw
//! patch 1d559c9a (GPL-3.0-or-later), co-authored by Claude Fable 5.2.
//! https://github.com/tomk134/vodka-fw/tree/02792df2492a711c77b4903384f251dcb30741f6
//!
//! A reflected edge supplies texture where the warp would repeat a single
//! scanline. It cannot recover the scene beyond the camera's field of view.

use std::sync::{Arc, Mutex};

use windows::Win32::Graphics::Direct3D12::*;
use windows::Win32::Graphics::Dxgi::Common::*;
use windows::core::s;

use super::{Host, NgxLatewarpState, View, WarpFrameInputs, transition};

const READ: D3D12_RESOURCE_STATES = D3D12_RESOURCE_STATE_NON_PIXEL_SHADER_RESOURCE;
const WRITE: D3D12_RESOURCE_STATES = D3D12_RESOURCE_STATE_UNORDERED_ACCESS;
const SLOTS: usize = 8;
const VIEWS: u32 = 4;
const DEPTH: DXGI_FORMAT = DXGI_FORMAT_R32_FLOAT;

const SHADER: &str = r#"
cbuffer Bounds : register(b0) {
    int2 colorSize, depthSize;
    int2 colorPad, depthPad;
};
Texture2D<float4> colorIn : register(t0);
Texture2D<float> depthIn : register(t1);
RWTexture2D<float4> colorOut : register(u0);
RWTexture2D<float> depthOut : register(u1);

// The margin on either side never exceeds the source extent.
int2 mirrorPixel(int2 p, int2 size) {
    return min(max(p, -1 - p), 2 * size - 1 - p);
}

[numthreads(8, 8, 1)]
void main(uint3 tid : SV_DispatchThreadID) {
    int2 p = int2(tid.xy);
    if (all(p < colorSize + 2 * colorPad))
        colorOut[p] = colorIn.Load(int3(mirrorPixel(p - colorPad, colorSize), 0));
    if (all(p < depthSize + 2 * depthPad))
        depthOut[p] = depthIn.Load(int3(mirrorPixel(p - depthPad, depthSize), 0));
}
"#;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
struct Layout {
    size: [u32; 2],
    depth: [u32; 2],
    pad: u32,
    depth_pad: [u32; 2],
    format: DXGI_FORMAT,
    depth_srv: DXGI_FORMAT,
}

impl Layout {
    fn new(
        color: &D3D12_RESOURCE_DESC,
        depth: &D3D12_RESOURCE_DESC,
        output: &D3D12_RESOURCE_DESC,
        render: [u32; 2],
        pad: u32,
    ) -> Option<Self> {
        let plain = |d: &D3D12_RESOURCE_DESC| {
            d.Dimension == D3D12_RESOURCE_DIMENSION_TEXTURE2D
                && d.DepthOrArraySize == 1
                && d.SampleDesc.Count == 1
                && d.MipLevels == 1
        };
        if !(1..=256).contains(&pad)
            || !plain(color)
            || !plain(depth)
            || !plain(output)
            || color
                .Flags
                .contains(D3D12_RESOURCE_FLAG_DENY_SHADER_RESOURCE)
            || depth
                .Flags
                .contains(D3D12_RESOURCE_FLAG_DENY_SHADER_RESOURCE)
            || !output
                .Flags
                .contains(D3D12_RESOURCE_FLAG_ALLOW_UNORDERED_ACCESS)
            || (color.Width, color.Height) != (output.Width, output.Height)
            || u64::from(render[0]) > depth.Width
            || render[1] > depth.Height
        {
            return None;
        }
        // Preserve the stored values. A typed sRGB SRV would decode them
        // before the UNORM UAV store, and integer views cannot bind here.
        let format = match color.Format {
            DXGI_FORMAT_R8G8B8A8_TYPELESS | DXGI_FORMAT_R8G8B8A8_UNORM => {
                DXGI_FORMAT_R8G8B8A8_UNORM
            }
            DXGI_FORMAT_B8G8R8A8_TYPELESS | DXGI_FORMAT_B8G8R8A8_UNORM => {
                DXGI_FORMAT_B8G8R8A8_UNORM
            }
            DXGI_FORMAT_R10G10B10A2_TYPELESS | DXGI_FORMAT_R10G10B10A2_UNORM => {
                DXGI_FORMAT_R10G10B10A2_UNORM
            }
            DXGI_FORMAT_R16G16B16A16_TYPELESS | DXGI_FORMAT_R16G16B16A16_FLOAT => {
                DXGI_FORMAT_R16G16B16A16_FLOAT
            }
            _ => return None,
        };
        if format != output.Format {
            return None;
        }
        // Plane zero of a typeless depth/stencil resource is the depth.
        // A fully typed DSV resource cannot be reinterpreted as an SRV.
        let depth_srv = match depth.Format {
            DXGI_FORMAT_R32_TYPELESS | DXGI_FORMAT_R32_FLOAT => DEPTH,
            DXGI_FORMAT_R16_TYPELESS | DXGI_FORMAT_R16_UNORM => DXGI_FORMAT_R16_UNORM,
            DXGI_FORMAT_R24G8_TYPELESS => DXGI_FORMAT_R24_UNORM_X8_TYPELESS,
            DXGI_FORMAT_R32G8X24_TYPELESS => DXGI_FORMAT_R32_FLOAT_X8X24_TYPELESS,
            _ => return None,
        };
        let size = [u32::try_from(color.Width).ok()?, color.Height];
        let limit = D3D12_REQ_TEXTURE2D_U_OR_V_DIMENSION;
        let mut depth_pad = [0; 2];
        for i in 0..2 {
            if size[i] < pad || size[i] > limit - 2 * pad || !(1..=limit).contains(&render[i]) {
                return None;
            }
            // Scale each axis independently, to the nearest depth texel.
            let n = (pad * render[i] + size[i] / 2) / size[i];
            if n == 0 || n > render[i] || render[i] + 2 * n > limit {
                return None;
            }
            depth_pad[i] = n;
        }
        let plan = Self {
            size,
            depth: render,
            pad,
            depth_pad,
            format,
            depth_srv,
        };
        let pixels = |[w, h]: [u32; 2]| u64::from(w) * u64::from(h);
        let bpp = if format == DXGI_FORMAT_R16G16B16A16_FLOAT {
            8
        } else {
            4
        };
        let bytes = 2 * bpp * pixels(plan.wide()) + 4 * pixels(plan.wide_depth());
        // Bound the payload even for a legal but extremely large D3D texture.
        (bytes <= 256 * 1024 * 1024).then_some(plan)
    }

    fn wide(self) -> [u32; 2] {
        self.size.map(|n| n + 2 * self.pad)
    }

    fn wide_depth(self) -> [u32; 2] {
        [0, 1].map(|i| self.depth[i] + 2 * self.depth_pad[i])
    }

    fn constants(self) -> [u32; 8] {
        let [w, h] = self.size;
        let [dw, dh] = self.depth;
        let [dx, dy] = self.depth_pad;
        [w, h, dw, dh, self.pad, self.pad, dx, dy]
    }

    fn crop(self) -> D3D12_BOX {
        D3D12_BOX {
            left: self.pad,
            top: self.pad,
            front: 0,
            right: self.pad + self.size[0],
            bottom: self.pad + self.size[1],
            back: 1,
        }
    }

    fn camera(self, view: &View) -> View {
        let mut wide = *view;
        // Row vectors. Scale the projection's columns and its inverse's rows.
        for i in 0..2 {
            let scale = f64::from(self.size[i]) / f64::from(self.wide()[i]);
            for j in 0..4 {
                wide.to_clip[j][i] *= scale;
                wide.from_clip[i][j] /= scale;
            }
        }
        wide
    }
}

struct Pass {
    root: ID3D12RootSignature,
    pipeline: ID3D12PipelineState,
    heap: ID3D12DescriptorHeap,
    slots: [Arc<()>; SLOTS],
}

impl Pass {
    fn new(device: &ID3D12Device) -> windows::core::Result<Self> {
        let range = |kind, at| D3D12_DESCRIPTOR_RANGE {
            RangeType: kind,
            NumDescriptors: 2,
            OffsetInDescriptorsFromTableStart: at,
            ..Default::default()
        };
        let ranges = [
            range(D3D12_DESCRIPTOR_RANGE_TYPE_SRV, 0),
            range(D3D12_DESCRIPTOR_RANGE_TYPE_UAV, 2),
        ];
        let root = crate::host::root_signature_from_params(
            device,
            &[
                crate::host::root_param_constants(0, 8),
                D3D12_ROOT_PARAMETER {
                    ParameterType: D3D12_ROOT_PARAMETER_TYPE_DESCRIPTOR_TABLE,
                    Anonymous: D3D12_ROOT_PARAMETER_0 {
                        DescriptorTable: D3D12_ROOT_DESCRIPTOR_TABLE {
                            NumDescriptorRanges: ranges.len() as u32,
                            pDescriptorRanges: ranges.as_ptr(),
                        },
                    },
                    ShaderVisibility: D3D12_SHADER_VISIBILITY_ALL,
                },
            ],
        )?;
        let code = crate::host::compile(SHADER, s!("main"), s!("cs_5_1"))?;
        // SAFETY: the PSO description borrows the root and bytecode for creation.
        unsafe {
            let pipeline =
                device.CreateComputePipelineState(&D3D12_COMPUTE_PIPELINE_STATE_DESC {
                    pRootSignature: std::mem::transmute_copy(&root),
                    CS: D3D12_SHADER_BYTECODE {
                        pShaderBytecode: code.as_ptr().cast(),
                        BytecodeLength: code.len(),
                    },
                    ..Default::default()
                })?;
            let heap = device.CreateDescriptorHeap(&D3D12_DESCRIPTOR_HEAP_DESC {
                Type: D3D12_DESCRIPTOR_HEAP_TYPE_CBV_SRV_UAV,
                NumDescriptors: SLOTS as u32 * VIEWS,
                Flags: D3D12_DESCRIPTOR_HEAP_FLAG_SHADER_VISIBLE,
                NodeMask: 0,
            })?;
            Ok(Self {
                root,
                pipeline,
                heap,
                slots: std::array::from_fn(|_| Arc::new(())),
            })
        }
    }

    fn dispatch(
        &self,
        device: &ID3D12Device,
        list: &ID3D12GraphicsCommandList,
        slot: usize,
        color: &ID3D12Resource,
        depth: &ID3D12Resource,
        targets: &Targets,
    ) {
        let layout = targets.layout;
        let constants = layout.constants();
        let [x, y] = [0, 1].map(|i| layout.wide()[i].max(layout.wide_depth()[i]).div_ceil(8));
        // SAFETY: the slot is exclusively leased until this list retires. Both
        // inputs are in READ. Only our two private UAVs change state here.
        unsafe {
            let step =
                device.GetDescriptorHandleIncrementSize(D3D12_DESCRIPTOR_HEAP_TYPE_CBV_SRV_UAV);
            let offset = slot as u32 * VIEWS * step;
            let cpu = |i: u32| D3D12_CPU_DESCRIPTOR_HANDLE {
                ptr: self.heap.GetCPUDescriptorHandleForHeapStart().ptr
                    + (offset + i * step) as usize,
            };
            let gpu = D3D12_GPU_DESCRIPTOR_HANDLE {
                ptr: self.heap.GetGPUDescriptorHandleForHeapStart().ptr + u64::from(offset),
            };
            for (i, src, dst, format) in [
                (0, color, &targets.color, layout.format),
                (1, depth, &targets.depth, layout.depth_srv),
            ] {
                let srv = D3D12_SHADER_RESOURCE_VIEW_DESC {
                    Format: format,
                    ViewDimension: D3D12_SRV_DIMENSION_TEXTURE2D,
                    Shader4ComponentMapping: D3D12_DEFAULT_SHADER_4_COMPONENT_MAPPING,
                    Anonymous: D3D12_SHADER_RESOURCE_VIEW_DESC_0 {
                        Texture2D: D3D12_TEX2D_SRV {
                            MipLevels: 1,
                            ..Default::default()
                        },
                    },
                };
                device.CreateShaderResourceView(src, Some(&srv), cpu(i));
                // These are our own fully typed, single-mip textures.
                device.CreateUnorderedAccessView(dst, None, None, cpu(i + 2));
            }
            list.SetDescriptorHeaps(&[Some(self.heap.clone())]);
            list.SetComputeRootSignature(&self.root);
            list.SetPipelineState(&self.pipeline);
            list.SetComputeRoot32BitConstants(0, 8, constants.as_ptr().cast(), 0);
            list.SetComputeRootDescriptorTable(1, gpu);
            let barriers = |from, to| {
                [
                    transition(&targets.color, from, to),
                    transition(&targets.depth, from, to),
                ]
            };
            list.ResourceBarrier(&barriers(READ, WRITE));
            list.Dispatch(x, y, 1);
            list.ResourceBarrier(&barriers(WRITE, READ));
        }
    }
}

struct Targets {
    layout: Layout,
    ngx: Mutex<NgxLatewarpState>,
    color: ID3D12Resource,
    depth: ID3D12Resource,
    out: ID3D12Resource,
}

impl Targets {
    fn new(device: &ID3D12Device, layout: Layout) -> Option<Self> {
        for (format, write) in [
            (layout.format, true),
            (layout.depth_srv, false),
            (DEPTH, true),
        ] {
            let mut support = D3D12_FEATURE_DATA_FORMAT_SUPPORT {
                Format: format,
                ..Default::default()
            };
            // SAFETY: a plain query into a matching, live support structure.
            unsafe {
                device
                    .CheckFeatureSupport(
                        D3D12_FEATURE_FORMAT_SUPPORT,
                        (&raw mut support).cast(),
                        size_of_val(&support) as u32,
                    )
                    .ok()?;
            }
            let mut required = D3D12_FORMAT_SUPPORT1_TEXTURE2D | D3D12_FORMAT_SUPPORT1_SHADER_LOAD;
            if write {
                required |= D3D12_FORMAT_SUPPORT1_TYPED_UNORDERED_ACCESS_VIEW
                    | D3D12_FORMAT_SUPPORT1_SHADER_SAMPLE;
                if !support
                    .Support2
                    .contains(D3D12_FORMAT_SUPPORT2_UAV_TYPED_STORE)
                {
                    return None;
                }
            }
            if !support.Support1.contains(required) {
                return None;
            }
        }
        let texture = |[width, height]: [u32; 2], format, state| {
            let heap = D3D12_HEAP_PROPERTIES {
                Type: D3D12_HEAP_TYPE_DEFAULT,
                ..Default::default()
            };
            let desc = D3D12_RESOURCE_DESC {
                Dimension: D3D12_RESOURCE_DIMENSION_TEXTURE2D,
                Width: u64::from(width),
                Height: height,
                DepthOrArraySize: 1,
                MipLevels: 1,
                Format: format,
                SampleDesc: DXGI_SAMPLE_DESC {
                    Count: 1,
                    Quality: 0,
                },
                Flags: D3D12_RESOURCE_FLAG_ALLOW_UNORDERED_ACCESS,
                ..Default::default()
            };
            let mut made: Option<ID3D12Resource> = None;
            // SAFETY: checked extent and typed UAV format, default heap.
            unsafe {
                device
                    .CreateCommittedResource(
                        &heap,
                        D3D12_HEAP_FLAG_NONE,
                        &desc,
                        state,
                        None,
                        &mut made,
                    )
                    .ok()?;
            }
            made.inspect(|t| crate::hostmem::committed(crate::hostmem::Pool::FrameGen, &heap, t))
        };
        Some(Self {
            layout,
            ngx: Mutex::new(NgxLatewarpState::new()?),
            color: texture(layout.wide(), layout.format, READ)?,
            depth: texture(layout.wide_depth(), DEPTH, READ)?,
            out: texture(layout.wide(), layout.format, WRITE)?,
        })
    }

    fn crop(&self, list: &ID3D12GraphicsCommandList, output: &ID3D12Resource) {
        let src = D3D12_RESOURCE_STATE_COPY_SOURCE;
        let dst = D3D12_RESOURCE_STATE_COPY_DEST;
        // SAFETY: matching formats, full-sized destination and a checked center
        // box. Both textures are in WRITE on entry and restored before return.
        unsafe {
            let location = |r: &ID3D12Resource| D3D12_TEXTURE_COPY_LOCATION {
                pResource: std::mem::transmute_copy(r),
                Type: D3D12_TEXTURE_COPY_TYPE_SUBRESOURCE_INDEX,
                Anonymous: D3D12_TEXTURE_COPY_LOCATION_0 {
                    SubresourceIndex: 0,
                },
            };
            list.ResourceBarrier(&[
                transition(&self.out, WRITE, src),
                transition(output, WRITE, dst),
            ]);
            list.CopyTextureRegion(
                &location(output),
                0,
                0,
                0,
                &location(&self.out),
                Some(&self.layout.crop()),
            );
            list.ResourceBarrier(&[
                transition(&self.out, src, WRITE),
                transition(output, dst, WRITE),
            ]);
        }
    }
}

/// The calling list holds this through its completion fence, even if NGX
/// failed after the dispatch. No modulo reuse of live descriptor ranges.
#[must_use]
pub(crate) struct Hold {
    _slot: Arc<()>,
    _pass: Arc<Pass>,
    _targets: Arc<Targets>,
    _resources: [ID3D12Resource; 3],
}

#[derive(Default)]
pub(super) struct Margin {
    pass: Option<Arc<Pass>>,
    targets: [Option<Arc<Targets>>; 2],
    failed: bool,
}

fn free_slot<T>(slots: &[Arc<T>]) -> Option<usize> {
    slots.iter().position(|s| Arc::strong_count(s) == 1)
}

fn target_slot<T>(slots: &[Option<Arc<T>>], matches: impl Fn(&T) -> bool) -> Option<usize> {
    slots
        .iter()
        .position(|s| s.as_deref().is_some_and(&matches))
        .or_else(|| {
            slots
                .iter()
                .position(|s| s.as_ref().is_none_or(|t| Arc::strong_count(t) == 1))
        })
}

fn trim_idle<T>(targets: &mut [Option<Arc<T>>]) -> bool {
    let mut busy = false;
    for entry in targets {
        if let Some(target) = entry {
            if Arc::strong_count(target) == 1 {
                *entry = None;
            } else {
                busy = true;
            }
        }
    }
    busy
}

impl Margin {
    fn disable(&mut self) {
        // No retry this session. Only in-flight guards need these now.
        self.failed = true;
        self.targets = [None, None];
        self.pass = None;
    }

    pub(super) fn before_resize(&mut self) {
        // Keep delayed guards visible to target_slot, so even across repeated
        // resizes at most two sets of textures and NGX handles can exist.
        self.trim_idle_targets();
    }

    /// True if a recorded list still owns a target set.
    pub(super) fn trim_idle_targets(&mut self) -> bool {
        trim_idle(&mut self.targets)
    }

    /// Inputs enter and leave in READ, output in WRITE. None means no
    /// commands recorded, so the caller can evaluate its original warp.
    #[allow(clippy::too_many_arguments)]
    pub(super) fn record(
        &mut self,
        host: &Host,
        list: &ID3D12GraphicsCommandList,
        color: &ID3D12Resource,
        output: &ID3D12Resource,
        inputs: &WarpFrameInputs,
        target: &View,
        pad: u32,
    ) -> Option<(bool, Hold)> {
        if pad == 0 || self.failed {
            return None;
        }
        // SAFETY: the caller owns all three textures for the recording.
        let layout = unsafe {
            Layout::new(
                &color.GetDesc(),
                &inputs.depth.GetDesc(),
                &output.GetDesc(),
                inputs.depth_size,
                pad,
            )?
        };
        if self.pass.is_none() {
            match Pass::new(&host.device) {
                Ok(pass) => self.pass = Some(Arc::new(pass)),
                Err(error) => {
                    tracing::warn!(%error, "frame warp: mirrored edge shader unavailable, using original warp");
                    self.disable();
                    return None;
                }
            }
        }
        let pass = self.pass.as_ref()?;
        let slot = free_slot(&pass.slots)?;
        // Both presentation paths submit to the same graphics queue. The
        // barriers order each use of the shared textures. Never reconfigure
        // an NGX handle for a different size while it can still be in use.
        let index = target_slot(&self.targets, |t| t.layout == layout)?;
        let entry = &mut self.targets[index];
        if entry.as_ref().is_none_or(|t| t.layout != layout) {
            *entry = None;
            let Some(made) = Targets::new(&host.device, layout) else {
                tracing::warn!(
                    ?layout,
                    "frame warp: mirrored edge targets unavailable, using original warp"
                );
                self.disable();
                return None;
            };
            tracing::info!(?layout, "frame warp: mirrored edge targets created");
            *entry = Some(Arc::new(made));
        }
        let targets = entry.as_ref()?;
        let hold = Hold {
            _slot: pass.slots[slot].clone(),
            _pass: pass.clone(),
            _targets: targets.clone(),
            _resources: [color.clone(), inputs.depth.clone(), output.clone()],
        };
        pass.dispatch(&host.device, list, slot, color, &inputs.depth, targets);
        let ok = targets
            .ngx
            .lock()
            .unwrap_or_else(|e| e.into_inner())
            .evaluate(
                list,
                &targets.color,
                &targets.depth,
                &targets.out,
                layout.wide(),
                layout.wide_depth(),
                inputs.depth_inverted,
                &layout.camera(target),
                &layout.camera(&inputs.view),
            );
        if ok {
            targets.crop(list, output);
        } else {
            self.disable();
        }
        Some((ok, hold))
    }
}

#[cfg(test)]
mod idle_target_tests {
    use super::*;

    #[test]
    fn off_releases_idle_targets_and_drains_busy_slots_after_completion() {
        let busy = Arc::new(1);
        let recorded = Arc::clone(&busy);
        let mut targets = [Some(busy), Some(Arc::new(2))];

        assert!(trim_idle(&mut targets));
        assert_eq!(targets[0].as_deref(), Some(&1));
        assert!(targets[1].is_none());
        drop(recorded);
        assert!(!trim_idle(&mut targets));
        assert!(targets.iter().all(Option::is_none));
    }
}

#[cfg(test)]
mod tests;
