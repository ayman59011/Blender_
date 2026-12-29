//! v3.3.0: Embedded SPIR-V Vulkan Compute shaders + real Android `libvulkan.so`
//! `vkCreateComputePipelines` / `vkCmdDispatch` runtime executor for all three kernels
//! (`PhysicsBurst`, `SculptSmooth`, `RenderVertexAO`) with zero external crates.

use crate::mesh::Mesh;

pub const SPIRV_MAGIC: u32 = 0x0723_0203;

pub const PHYSICS_BURST_SPV: &[u8] = include_bytes!("../shaders/physics_burst.spv");
pub const SCULPT_SMOOTH_SPV: &[u8] = include_bytes!("../shaders/sculpt_smooth.spv");
pub const VERTEX_AO_SPV: &[u8] = include_bytes!("../shaders/vertex_ao.spv");

pub fn is_valid_spirv(bytes: &[u8]) -> bool {
    if bytes.len() < 20 || !bytes.len().is_multiple_of(4) {
        return false;
    }
    u32::from_le_bytes([bytes[0], bytes[1], bytes[2], bytes[3]]) == SPIRV_MAGIC
}

pub fn spirv_summary() -> String {
    format!(
        "SPIR-V(3/3 GPU): physics={}B, smooth={}B, ao={}B",
        PHYSICS_BURST_SPV.len(),
        SCULPT_SMOOTH_SPV.len(),
        VERTEX_AO_SPV.len()
    )
}

/// Packs mesh positions and triangle-derived vertex adjacency into `std430` buffers
/// matching `shaders/sculpt_smooth.comp`.
pub fn pack_sculpt_smooth_buffers(mesh: &Mesh) -> (Vec<[f32; 4]>, Vec<u32>, Vec<[u32; 2]>) {
    let vcount = mesh.vertices.len();
    let mut adj_lists: Vec<Vec<u32>> = vec![Vec::new(); vcount];
    for tri in mesh.indices.chunks_exact(3) {
        let (a, b, c) = (tri[0] as usize, tri[1] as usize, tri[2] as usize);
        if a < vcount && b < vcount && c < vcount {
            adj_lists[a].push(b as u32);
            adj_lists[a].push(c as u32);
            adj_lists[b].push(a as u32);
            adj_lists[b].push(c as u32);
            adj_lists[c].push(a as u32);
            adj_lists[c].push(b as u32);
        }
    }
    let pos: Vec<[f32; 4]> = mesh
        .vertices
        .iter()
        .map(|v| [v.pos[0], v.pos[1], v.pos[2], 1.0])
        .collect();
    let mut adj_flat = Vec::new();
    let mut spans = Vec::with_capacity(vcount);
    for list in adj_lists {
        let off = adj_flat.len() as u32;
        let cnt = list.len() as u32;
        adj_flat.extend_from_slice(&list);
        spans.push([off, cnt]);
    }
    if adj_flat.is_empty() {
        adj_flat.push(0); // Ensure valid non-zero VkBuffer allocation
    }
    (pos, adj_flat, spans)
}

/// Packs mesh positions, normals, and AO sampling stride into `std430` buffers
/// matching `shaders/vertex_ao.comp`.
pub fn pack_vertex_ao_buffers(mesh: &Mesh) -> (Vec<[f32; 4]>, Vec<[f32; 4]>, u32) {
    let pos: Vec<[f32; 4]> = mesh
        .vertices
        .iter()
        .map(|v| [v.pos[0], v.pos[1], v.pos[2], 1.0])
        .collect();
    let nrm: Vec<[f32; 4]> = mesh
        .vertices
        .iter()
        .map(|v| [v.normal[0], v.normal[1], v.normal[2], 0.0])
        .collect();
    let stride = (mesh.vertices.len() / 64).max(1) as u32;
    (pos, nrm, stride)
}

#[cfg(target_os = "android")]
mod gpu {
    use super::{
        pack_sculpt_smooth_buffers, pack_vertex_ao_buffers, PHYSICS_BURST_SPV, SCULPT_SMOOTH_SPV,
        VERTEX_AO_SPV,
    };
    use crate::mesh::Mesh;
    use std::ffi::{c_char, c_void, CString};
    use std::ptr;
    use std::time::Instant;

    const RTLD_NOW: i32 = 2;
    const VK_SUCCESS: i32 = 0;
    const VK_QUEUE_COMPUTE_BIT: u32 = 0x0000_0002;
    const VK_SHADER_STAGE_COMPUTE_BIT: u32 = 0x0000_0020;
    const VK_DESCRIPTOR_TYPE_STORAGE_BUFFER: u32 = 7;
    const VK_BUFFER_USAGE_STORAGE_BUFFER_BIT: u32 = 0x0000_0020;
    const VK_SHARING_MODE_EXCLUSIVE: u32 = 0;
    const VK_MEMORY_PROPERTY_HOST_VISIBLE_BIT: u32 = 0x0000_0002;
    const VK_MEMORY_PROPERTY_HOST_COHERENT_BIT: u32 = 0x0000_0004;
    const VK_COMMAND_POOL_CREATE_RESET_COMMAND_BUFFER_BIT: u32 = 0x0000_0002;
    const VK_COMMAND_BUFFER_LEVEL_PRIMARY: u32 = 0;
    const VK_PIPELINE_BIND_POINT_COMPUTE: u32 = 1;
    const VK_STRUCTURE_TYPE_APPLICATION_INFO: u32 = 0;
    const VK_STRUCTURE_TYPE_INSTANCE_CREATE_INFO: u32 = 1;
    const VK_STRUCTURE_TYPE_DEVICE_QUEUE_CREATE_INFO: u32 = 2;
    const VK_STRUCTURE_TYPE_DEVICE_CREATE_INFO: u32 = 3;
    const VK_STRUCTURE_TYPE_SUBMIT_INFO: u32 = 4;
    const VK_STRUCTURE_TYPE_MEMORY_ALLOCATE_INFO: u32 = 5;
    const VK_STRUCTURE_TYPE_BUFFER_CREATE_INFO: u32 = 12;
    const VK_STRUCTURE_TYPE_SHADER_MODULE_CREATE_INFO: u32 = 16;
    const VK_STRUCTURE_TYPE_PIPELINE_SHADER_STAGE_CREATE_INFO: u32 = 18;
    const VK_STRUCTURE_TYPE_COMPUTE_PIPELINE_CREATE_INFO: u32 = 29;
    const VK_STRUCTURE_TYPE_PIPELINE_LAYOUT_CREATE_INFO: u32 = 30;
    const VK_STRUCTURE_TYPE_DESCRIPTOR_SET_LAYOUT_CREATE_INFO: u32 = 32;
    const VK_STRUCTURE_TYPE_DESCRIPTOR_POOL_CREATE_INFO: u32 = 33;
    const VK_STRUCTURE_TYPE_DESCRIPTOR_SET_ALLOCATE_INFO: u32 = 34;
    const VK_STRUCTURE_TYPE_WRITE_DESCRIPTOR_SET: u32 = 35;
    const VK_STRUCTURE_TYPE_COMMAND_POOL_CREATE_INFO: u32 = 39;
    const VK_STRUCTURE_TYPE_COMMAND_BUFFER_ALLOCATE_INFO: u32 = 40;
    const VK_STRUCTURE_TYPE_COMMAND_BUFFER_BEGIN_INFO: u32 = 42;

    extern "C" {
        fn dlopen(filename: *const c_char, flag: i32) -> *mut c_void;
        fn dlsym(handle: *mut c_void, symbol: *const c_char) -> *mut c_void;
        fn dlclose(handle: *mut c_void) -> i32;
    }

    #[repr(C)] struct VkAppInfo { s_type: u32, p_next: *const c_void, app: *const c_char, app_v: u32, eng: *const c_char, eng_v: u32, api: u32 }
    #[repr(C)] struct VkInstCI { s_type: u32, p_next: *const c_void, flags: u32, info: *const VkAppInfo, lc: u32, l: *const *const c_char, ec: u32, e: *const *const c_char }
    #[repr(C)] struct VkExtent3D { w: u32, h: u32, d: u32 }
    #[repr(C)] struct VkQueueFamilyProps { flags: u32, count: u32, ts: u32, gran: VkExtent3D }
    #[repr(C)] struct VkDevQueueCI { s_type: u32, p_next: *const c_void, flags: u32, qf: u32, qc: u32, prio: *const f32 }
    #[repr(C)] struct VkDevCI { s_type: u32, p_next: *const c_void, flags: u32, qic: u32, qi: *const VkDevQueueCI, lc: u32, l: *const *const c_char, ec: u32, e: *const *const c_char, feat: *const c_void }
    #[repr(C)] struct VkBufCI { s_type: u32, p_next: *const c_void, flags: u32, size: u64, usage: u32, sharing: u32, qfc: u32, qf: *const u32 }
    #[repr(C)] struct VkMemReq { size: u64, alignment: u64, type_bits: u32 }
    #[repr(C)] struct VkMemAllocInfo { s_type: u32, p_next: *const c_void, size: u64, type_idx: u32 }
    #[repr(C)] struct VkMemType { props: u32, heap: u32 }
    #[repr(C)] struct VkMemHeap { size: u64, flags: u32 }
    #[repr(C)] struct VkPhysMemProps { type_count: u32, types: [VkMemType; 32], heap_count: u32, heaps: [VkMemHeap; 16] }
    #[repr(C)] struct VkShaderCI { s_type: u32, p_next: *const c_void, flags: u32, code_size: usize, code: *const u32 }
    #[repr(C)] struct VkDslBinding { binding: u32, ty: u32, count: u32, stage: u32, imm: *const c_void }
    #[repr(C)] struct VkDslCI { s_type: u32, p_next: *const c_void, flags: u32, bc: u32, b: *const VkDslBinding }
    #[repr(C)] struct VkPushRange { stage: u32, offset: u32, size: u32 }
    #[repr(C)] struct VkPipeLayoutCI { s_type: u32, p_next: *const c_void, flags: u32, set_c: u32, sets: *const u64, pr_c: u32, prs: *const VkPushRange }
    #[repr(C)] struct VkStageCI { s_type: u32, p_next: *const c_void, flags: u32, stage: u32, module: u64, name: *const c_char, spec: *const c_void }
    #[repr(C)] struct VkCompPipeCI { s_type: u32, p_next: *const c_void, flags: u32, stage: VkStageCI, layout: u64, base: u64, base_idx: i32 }
    #[repr(C)] struct VkDescPoolSize { ty: u32, count: u32 }
    #[repr(C)] struct VkDescPoolCI { s_type: u32, p_next: *const c_void, flags: u32, max_sets: u32, psc: u32, ps: *const VkDescPoolSize }
    #[repr(C)] struct VkDescSetAI { s_type: u32, p_next: *const c_void, pool: u64, count: u32, layouts: *const u64 }
    #[repr(C)] struct VkDescBufInfo { buffer: u64, offset: u64, range: u64 }
    #[repr(C)] struct VkWriteDesc { s_type: u32, p_next: *const c_void, dst: u64, binding: u32, elem: u32, count: u32, ty: u32, img: *const c_void, buf: *const VkDescBufInfo, tex: *const c_void }
    #[repr(C)] struct VkCmdPoolCI { s_type: u32, p_next: *const c_void, flags: u32, qf: u32 }
    #[repr(C)] struct VkCmdBufAI { s_type: u32, p_next: *const c_void, pool: u64, level: u32, count: u32 }
    #[repr(C)] struct VkCmdBeginInfo { s_type: u32, p_next: *const c_void, flags: u32, inherit: *const c_void }
    #[repr(C)] struct VkSubmitInfo { s_type: u32, p_next: *const c_void, wc: u32, ws: *const u64, wstages: *const u32, cbc: u32, cbs: *const *mut c_void, sc: u32, ss: *const u64 }

    #[repr(C)] struct PushPhysics { count: u32, steps: u32, gravity: f32, dt: f32 }
    #[repr(C)] struct PushSmooth { count: u32, factor: f32 }
    #[repr(C)] struct PushVertexAo { count: u32, stride: u32, radius: f32 }

    struct VkBuf {
        buf: u64,
        mem: u64,
        size: u64,
    }

    struct VkComputeCtx {
        lib: *mut c_void,
        inst: *mut c_void,
        dev: *mut c_void,
        queue: *mut c_void,
        qf_idx: u32,
        mprops: VkPhysMemProps,
        destroy_inst: extern "system" fn(*mut c_void, *const c_void),
        destroy_dev: extern "system" fn(*mut c_void, *const c_void),
        create_buf: extern "system" fn(*mut c_void, *const VkBufCI, *const c_void, *mut u64) -> i32,
        destroy_buf: extern "system" fn(*mut c_void, u64, *const c_void),
        get_buf_req: extern "system" fn(*mut c_void, u64, *mut VkMemReq),
        alloc_mem: extern "system" fn(*mut c_void, *const VkMemAllocInfo, *const c_void, *mut u64) -> i32,
        free_mem: extern "system" fn(*mut c_void, u64, *const c_void),
        bind_buf: extern "system" fn(*mut c_void, u64, u64, u64) -> i32,
        map_mem: extern "system" fn(*mut c_void, u64, u64, u64, u32, *mut *mut c_void) -> i32,
        unmap_mem: extern "system" fn(*mut c_void, u64),
        create_sm: extern "system" fn(*mut c_void, *const VkShaderCI, *const c_void, *mut u64) -> i32,
        destroy_sm: extern "system" fn(*mut c_void, u64, *const c_void),
        create_dsl: extern "system" fn(*mut c_void, *const VkDslCI, *const c_void, *mut u64) -> i32,
        destroy_dsl: extern "system" fn(*mut c_void, u64, *const c_void),
        create_pl: extern "system" fn(*mut c_void, *const VkPipeLayoutCI, *const c_void, *mut u64) -> i32,
        destroy_pl: extern "system" fn(*mut c_void, u64, *const c_void),
        create_cp: extern "system" fn(*mut c_void, u64, u32, *const VkCompPipeCI, *const c_void, *mut u64) -> i32,
        destroy_pipe: extern "system" fn(*mut c_void, u64, *const c_void),
        create_dp: extern "system" fn(*mut c_void, *const VkDescPoolCI, *const c_void, *mut u64) -> i32,
        destroy_dp: extern "system" fn(*mut c_void, u64, *const c_void),
        alloc_ds: extern "system" fn(*mut c_void, *const VkDescSetAI, *mut u64) -> i32,
        update_ds: extern "system" fn(*mut c_void, u32, *const VkWriteDesc, u32, *const c_void),
        create_cpool: extern "system" fn(*mut c_void, *const VkCmdPoolCI, *const c_void, *mut u64) -> i32,
        destroy_cpool: extern "system" fn(*mut c_void, u64, *const c_void),
        alloc_cb: extern "system" fn(*mut c_void, *const VkCmdBufAI, *mut *mut c_void) -> i32,
        begin_cb: extern "system" fn(*mut c_void, *const VkCmdBeginInfo) -> i32,
        end_cb: extern "system" fn(*mut c_void) -> i32,
        cmd_bind_p: extern "system" fn(*mut c_void, u32, u64),
        cmd_bind_ds: extern "system" fn(*mut c_void, u32, u64, u32, u32, *const u64, u32, *const u32),
        cmd_push: extern "system" fn(*mut c_void, u64, u32, u32, u32, *const c_void),
        cmd_dispatch: extern "system" fn(*mut c_void, u32, u32, u32),
        queue_submit: extern "system" fn(*mut c_void, u32, *const VkSubmitInfo, u64) -> i32,
        queue_wait: extern "system" fn(*mut c_void) -> i32,
    }

    impl Drop for VkComputeCtx {
        fn drop(&mut self) {
            unsafe {
                (self.destroy_dev)(self.dev, ptr::null());
                (self.destroy_inst)(self.inst, ptr::null());
                dlclose(self.lib);
            }
        }
    }

    impl VkComputeCtx {
        fn new() -> Result<Self, String> {
            unsafe {
                let h = dlopen(CString::new("libvulkan.so").unwrap().as_ptr(), RTLD_NOW);
                if h.is_null() { return Err("libvulkan.so missing".to_string()); }
                let gipa_p = dlsym(h, CString::new("vkGetInstanceProcAddr").unwrap().as_ptr());
                if gipa_p.is_null() { dlclose(h); return Err("vkGetInstanceProcAddr missing".to_string()); }
                let gipa: extern "system" fn(*mut c_void, *const c_char) -> *mut c_void = std::mem::transmute(gipa_p);
                let create_inst_p = gipa(ptr::null_mut(), CString::new("vkCreateInstance").unwrap().as_ptr());
                if create_inst_p.is_null() { dlclose(h); return Err("vkCreateInstance missing".to_string()); }
                let create_inst: extern "system" fn(*const VkInstCI, *const c_void, *mut *mut c_void) -> i32 = std::mem::transmute(create_inst_p);

                let app_n = CString::new("BlenderMobileRS").unwrap();
                let eng_n = CString::new("BMRS-v3.3").unwrap();
                let ai = VkAppInfo { s_type: VK_STRUCTURE_TYPE_APPLICATION_INFO, p_next: ptr::null(), app: app_n.as_ptr(), app_v: 1, eng: eng_n.as_ptr(), eng_v: 1, api: 1 << 22 };
                let ici = VkInstCI { s_type: VK_STRUCTURE_TYPE_INSTANCE_CREATE_INFO, p_next: ptr::null(), flags: 0, info: &ai, lc: 0, l: ptr::null(), ec: 0, e: ptr::null() };
                let mut inst: *mut c_void = ptr::null_mut();
                if create_inst(&ici, ptr::null(), &mut inst) != VK_SUCCESS || inst.is_null() {
                    dlclose(h);
                    return Err("vkCreateInstance failed".to_string());
                }
                let li = |s: &str| gipa(inst, CString::new(s).unwrap().as_ptr());
                let destroy_inst: extern "system" fn(*mut c_void, *const c_void) = std::mem::transmute(li("vkDestroyInstance"));
                let enum_devs: extern "system" fn(*mut c_void, *mut u32, *mut *mut c_void) -> i32 = std::mem::transmute(li("vkEnumeratePhysicalDevices"));
                let get_qfs: extern "system" fn(*mut c_void, *mut u32, *mut VkQueueFamilyProps) = std::mem::transmute(li("vkGetPhysicalDeviceQueueFamilyProperties"));
                let get_mem: extern "system" fn(*mut c_void, *mut VkPhysMemProps) = std::mem::transmute(li("vkGetPhysicalDeviceMemoryProperties"));
                let create_dev: extern "system" fn(*mut c_void, *const VkDevCI, *const c_void, *mut *mut c_void) -> i32 = std::mem::transmute(li("vkCreateDevice"));
                let gdpa: extern "system" fn(*mut c_void, *const c_char) -> *mut c_void = std::mem::transmute(li("vkGetDeviceProcAddr"));

                let mut dc = 0u32;
                enum_devs(inst, &mut dc, ptr::null_mut());
                if dc == 0 { destroy_inst(inst, ptr::null()); dlclose(h); return Err("No Vulkan GPU".to_string()); }
                let mut devs = vec![ptr::null_mut(); dc as usize];
                enum_devs(inst, &mut dc, devs.as_mut_ptr());
                let phys = devs[0];

                let mut qfc = 0u32;
                get_qfs(phys, &mut qfc, ptr::null_mut());
                let mut qfs: Vec<VkQueueFamilyProps> = (0..qfc).map(|_| std::mem::zeroed()).collect();
                get_qfs(phys, &mut qfc, qfs.as_mut_ptr());
                let Some(qf_idx) = qfs.iter().position(|q| (q.flags & VK_QUEUE_COMPUTE_BIT) != 0 && q.count > 0).map(|i| i as u32) else {
                    destroy_inst(inst, ptr::null()); dlclose(h); return Err("No compute queue".to_string());
                };

                let prio = 1.0f32;
                let qci = VkDevQueueCI { s_type: VK_STRUCTURE_TYPE_DEVICE_QUEUE_CREATE_INFO, p_next: ptr::null(), flags: 0, qf: qf_idx, qc: 1, prio: &prio };
                let dci = VkDevCI { s_type: VK_STRUCTURE_TYPE_DEVICE_CREATE_INFO, p_next: ptr::null(), flags: 0, qic: 1, qi: &qci, lc: 0, l: ptr::null(), ec: 0, e: ptr::null(), feat: ptr::null() };
                let mut dev: *mut c_void = ptr::null_mut();
                if create_dev(phys, &dci, ptr::null(), &mut dev) != VK_SUCCESS || dev.is_null() {
                    destroy_inst(inst, ptr::null()); dlclose(h); return Err("vkCreateDevice failed".to_string());
                }

                let mut mprops: VkPhysMemProps = std::mem::zeroed();
                get_mem(phys, &mut mprops);
                let ld = |s: &str| gdpa(dev, CString::new(s).unwrap().as_ptr());
                let get_queue: extern "system" fn(*mut c_void, u32, u32, *mut *mut c_void) = std::mem::transmute(ld("vkGetDeviceQueue"));
                let mut queue: *mut c_void = ptr::null_mut();
                get_queue(dev, qf_idx, 0, &mut queue);

                Ok(Self {
                    lib: h, inst, dev, queue, qf_idx, mprops,
                    destroy_inst,
                    destroy_dev: std::mem::transmute(ld("vkDestroyDevice")),
                    create_buf: std::mem::transmute(ld("vkCreateBuffer")),
                    destroy_buf: std::mem::transmute(ld("vkDestroyBuffer")),
                    get_buf_req: std::mem::transmute(ld("vkGetBufferMemoryRequirements")),
                    alloc_mem: std::mem::transmute(ld("vkAllocateMemory")),
                    free_mem: std::mem::transmute(ld("vkFreeMemory")),
                    bind_buf: std::mem::transmute(ld("vkBindBufferMemory")),
                    map_mem: std::mem::transmute(ld("vkMapMemory")),
                    unmap_mem: std::mem::transmute(ld("vkUnmapMemory")),
                    create_sm: std::mem::transmute(ld("vkCreateShaderModule")),
                    destroy_sm: std::mem::transmute(ld("vkDestroyShaderModule")),
                    create_dsl: std::mem::transmute(ld("vkCreateDescriptorSetLayout")),
                    destroy_dsl: std::mem::transmute(ld("vkDestroyDescriptorSetLayout")),
                    create_pl: std::mem::transmute(ld("vkCreatePipelineLayout")),
                    destroy_pl: std::mem::transmute(ld("vkDestroyPipelineLayout")),
                    create_cp: std::mem::transmute(ld("vkCreateComputePipelines")),
                    destroy_pipe: std::mem::transmute(ld("vkDestroyPipeline")),
                    create_dp: std::mem::transmute(ld("vkCreateDescriptorPool")),
                    destroy_dp: std::mem::transmute(ld("vkDestroyDescriptorPool")),
                    alloc_ds: std::mem::transmute(ld("vkAllocateDescriptorSets")),
                    update_ds: std::mem::transmute(ld("vkUpdateDescriptorSets")),
                    create_cpool: std::mem::transmute(ld("vkCreateCommandPool")),
                    destroy_cpool: std::mem::transmute(ld("vkDestroyCommandPool")),
                    alloc_cb: std::mem::transmute(ld("vkAllocateCommandBuffers")),
                    begin_cb: std::mem::transmute(ld("vkBeginCommandBuffer")),
                    end_cb: std::mem::transmute(ld("vkEndCommandBuffer")),
                    cmd_bind_p: std::mem::transmute(ld("vkCmdBindPipeline")),
                    cmd_bind_ds: std::mem::transmute(ld("vkCmdBindDescriptorSets")),
                    cmd_push: std::mem::transmute(ld("vkCmdPushConstants")),
                    cmd_dispatch: std::mem::transmute(ld("vkCmdDispatch")),
                    queue_submit: std::mem::transmute(ld("vkQueueSubmit")),
                    queue_wait: std::mem::transmute(ld("vkQueueWaitIdle")),
                })
            }
        }

        fn find_mem(&self, bits: u32) -> Option<u32> {
            let want = VK_MEMORY_PROPERTY_HOST_VISIBLE_BIT | VK_MEMORY_PROPERTY_HOST_COHERENT_BIT;
            (0..self.mprops.type_count).find(|&i| (bits & (1 << i)) != 0 && (self.mprops.types[i as usize].props & want) == want)
        }

        fn create_ssbo(&self, size: u64) -> Result<VkBuf, String> {
            let sz = size.max(4);
            unsafe {
                let bci = VkBufCI { s_type: VK_STRUCTURE_TYPE_BUFFER_CREATE_INFO, p_next: ptr::null(), flags: 0, size: sz, usage: VK_BUFFER_USAGE_STORAGE_BUFFER_BIT, sharing: VK_SHARING_MODE_EXCLUSIVE, qfc: 0, qf: ptr::null() };
                let mut buf = 0u64;
                if (self.create_buf)(self.dev, &bci, ptr::null(), &mut buf) != VK_SUCCESS {
                    return Err("vkCreateBuffer failed".to_string());
                }
                let mut req: VkMemReq = std::mem::zeroed();
                (self.get_buf_req)(self.dev, buf, &mut req);
                let Some(mt) = self.find_mem(req.type_bits) else {
                    (self.destroy_buf)(self.dev, buf, ptr::null());
                    return Err("No host-visible memory type".to_string());
                };
                let mut mem = 0u64;
                if (self.alloc_mem)(self.dev, &VkMemAllocInfo { s_type: VK_STRUCTURE_TYPE_MEMORY_ALLOCATE_INFO, p_next: ptr::null(), size: req.size, type_idx: mt }, ptr::null(), &mut mem) != VK_SUCCESS {
                    (self.destroy_buf)(self.dev, buf, ptr::null());
                    return Err("vkAllocateMemory failed".to_string());
                }
                (self.bind_buf)(self.dev, buf, mem, 0);
                Ok(VkBuf { buf, mem, size: sz })
            }
        }

        fn free_ssbo(&self, b: &VkBuf) {
            unsafe {
                (self.free_mem)(self.dev, b.mem, ptr::null());
                (self.destroy_buf)(self.dev, b.buf, ptr::null());
            }
        }

        fn upload<T: Copy>(&self, b: &VkBuf, data: &[T]) {
            let bytes = std::mem::size_of_val(data);
            if bytes == 0 { return; }
            unsafe {
                let mut mapped: *mut c_void = ptr::null_mut();
                (self.map_mem)(self.dev, b.mem, 0, bytes as u64, 0, &mut mapped);
                ptr::copy_nonoverlapping(data.as_ptr() as *const u8, mapped as *mut u8, bytes);
                (self.unmap_mem)(self.dev, b.mem);
            }
        }

        fn download<T: Copy + Default>(&self, b: &VkBuf, count: usize) -> Vec<T> {
            let mut out = vec![T::default(); count];
            let bytes = count * std::mem::size_of::<T>();
            if bytes == 0 { return out; }
            unsafe {
                let mut mapped: *mut c_void = ptr::null_mut();
                (self.map_mem)(self.dev, b.mem, 0, bytes as u64, 0, &mut mapped);
                ptr::copy_nonoverlapping(mapped as *const u8, out.as_mut_ptr() as *mut u8, bytes);
                (self.unmap_mem)(self.dev, b.mem);
            }
            out
        }

        fn dispatch_once(&self, spv: &[u8], bufs: &[&VkBuf], push: &[u8], groups_x: u32) -> Result<(), String> {
            unsafe {
                let words: Vec<u32> = spv.chunks_exact(4).map(|c| u32::from_le_bytes([c[0], c[1], c[2], c[3]])).collect();
                let mut sm = 0u64;
                let sm_rc = (self.create_sm)(self.dev, &VkShaderCI { s_type: VK_STRUCTURE_TYPE_SHADER_MODULE_CREATE_INFO, p_next: ptr::null(), flags: 0, code_size: words.len() * 4, code: words.as_ptr() }, ptr::null(), &mut sm);
                if sm_rc != VK_SUCCESS { return Err(format!("vkCreateShaderModule failed ({sm_rc})")); }

                let bindings: Vec<VkDslBinding> = (0..bufs.len() as u32)
                    .map(|i| VkDslBinding { binding: i, ty: VK_DESCRIPTOR_TYPE_STORAGE_BUFFER, count: 1, stage: VK_SHADER_STAGE_COMPUTE_BIT, imm: ptr::null() })
                    .collect();
                let mut dsl = 0u64;
                (self.create_dsl)(self.dev, &VkDslCI { s_type: VK_STRUCTURE_TYPE_DESCRIPTOR_SET_LAYOUT_CREATE_INFO, p_next: ptr::null(), flags: 0, bc: bindings.len() as u32, b: bindings.as_ptr() }, ptr::null(), &mut dsl);
                let pr = VkPushRange { stage: VK_SHADER_STAGE_COMPUTE_BIT, offset: 0, size: push.len() as u32 };
                let mut pl = 0u64;
                (self.create_pl)(self.dev, &VkPipeLayoutCI { s_type: VK_STRUCTURE_TYPE_PIPELINE_LAYOUT_CREATE_INFO, p_next: ptr::null(), flags: 0, set_c: 1, sets: &dsl, pr_c: if push.is_empty() { 0 } else { 1 }, prs: if push.is_empty() { ptr::null() } else { &pr } }, ptr::null(), &mut pl);

                let entry = CString::new("main").unwrap();
                let cpci = VkCompPipeCI {
                    s_type: VK_STRUCTURE_TYPE_COMPUTE_PIPELINE_CREATE_INFO, p_next: ptr::null(), flags: 0,
                    stage: VkStageCI { s_type: VK_STRUCTURE_TYPE_PIPELINE_SHADER_STAGE_CREATE_INFO, p_next: ptr::null(), flags: 0, stage: VK_SHADER_STAGE_COMPUTE_BIT, module: sm, name: entry.as_ptr(), spec: ptr::null() },
                    layout: pl, base: 0, base_idx: -1,
                };
                let mut pipe = 0u64;
                let p_rc = (self.create_cp)(self.dev, 0, 1, &cpci, ptr::null(), &mut pipe);
                if p_rc != VK_SUCCESS {
                    (self.destroy_pl)(self.dev, pl, ptr::null());
                    (self.destroy_dsl)(self.dev, dsl, ptr::null());
                    (self.destroy_sm)(self.dev, sm, ptr::null());
                    return Err(format!("vkCreateComputePipelines failed ({p_rc})"));
                }

                let ps = VkDescPoolSize { ty: VK_DESCRIPTOR_TYPE_STORAGE_BUFFER, count: bufs.len() as u32 };
                let mut dp = 0u64;
                (self.create_dp)(self.dev, &VkDescPoolCI { s_type: VK_STRUCTURE_TYPE_DESCRIPTOR_POOL_CREATE_INFO, p_next: ptr::null(), flags: 0, max_sets: 1, psc: 1, ps: &ps }, ptr::null(), &mut dp);
                let mut ds = 0u64;
                (self.alloc_ds)(self.dev, &VkDescSetAI { s_type: VK_STRUCTURE_TYPE_DESCRIPTOR_SET_ALLOCATE_INFO, p_next: ptr::null(), pool: dp, count: 1, layouts: &dsl }, &mut ds);
                let buf_infos: Vec<VkDescBufInfo> = bufs.iter().map(|b| VkDescBufInfo { buffer: b.buf, offset: 0, range: b.size }).collect();
                let writes: Vec<VkWriteDesc> = buf_infos.iter().enumerate()
                    .map(|(i, bi)| VkWriteDesc { s_type: VK_STRUCTURE_TYPE_WRITE_DESCRIPTOR_SET, p_next: ptr::null(), dst: ds, binding: i as u32, elem: 0, count: 1, ty: VK_DESCRIPTOR_TYPE_STORAGE_BUFFER, img: ptr::null(), buf: bi, tex: ptr::null() })
                    .collect();
                (self.update_ds)(self.dev, writes.len() as u32, writes.as_ptr(), 0, ptr::null());

                let mut cpool = 0u64;
                (self.create_cpool)(self.dev, &VkCmdPoolCI { s_type: VK_STRUCTURE_TYPE_COMMAND_POOL_CREATE_INFO, p_next: ptr::null(), flags: VK_COMMAND_POOL_CREATE_RESET_COMMAND_BUFFER_BIT, qf: self.qf_idx }, ptr::null(), &mut cpool);
                let mut cb: *mut c_void = ptr::null_mut();
                (self.alloc_cb)(self.dev, &VkCmdBufAI { s_type: VK_STRUCTURE_TYPE_COMMAND_BUFFER_ALLOCATE_INFO, p_next: ptr::null(), pool: cpool, level: VK_COMMAND_BUFFER_LEVEL_PRIMARY, count: 1 }, &mut cb);
                (self.begin_cb)(cb, &VkCmdBeginInfo { s_type: VK_STRUCTURE_TYPE_COMMAND_BUFFER_BEGIN_INFO, p_next: ptr::null(), flags: 1, inherit: ptr::null() });
                (self.cmd_bind_p)(cb, VK_PIPELINE_BIND_POINT_COMPUTE, pipe);
                (self.cmd_bind_ds)(cb, VK_PIPELINE_BIND_POINT_COMPUTE, pl, 0, 1, &ds, 0, ptr::null());
                if !push.is_empty() {
                    (self.cmd_push)(cb, pl, VK_SHADER_STAGE_COMPUTE_BIT, 0, push.len() as u32, push.as_ptr() as *const c_void);
                }
                (self.cmd_dispatch)(cb, groups_x.max(1), 1, 1);
                (self.end_cb)(cb);

                let si = VkSubmitInfo { s_type: VK_STRUCTURE_TYPE_SUBMIT_INFO, p_next: ptr::null(), wc: 0, ws: ptr::null(), wstages: ptr::null(), cbc: 1, cbs: &cb, sc: 0, ss: ptr::null() };
                (self.queue_submit)(self.queue, 1, &si, 0);
                (self.queue_wait)(self.queue);

                (self.destroy_cpool)(self.dev, cpool, ptr::null());
                (self.destroy_dp)(self.dev, dp, ptr::null());
                (self.destroy_pipe)(self.dev, pipe, ptr::null());
                (self.destroy_pl)(self.dev, pl, ptr::null());
                (self.destroy_dsl)(self.dev, dsl, ptr::null());
                (self.destroy_sm)(self.dev, sm, ptr::null());
                Ok(())
            }
        }
    }

    pub fn run_physics_vulkan(count: usize, steps: usize, gravity: f32) -> Result<(f32, u64), String> {
        let t0 = Instant::now();
        let n = count.clamp(64, 16_384);
        let ctx = VkComputeCtx::new()?;
        let b_pos = ctx.create_ssbo((n * 4) as u64)?;
        let b_vel = match ctx.create_ssbo((n * 4) as u64) {
            Ok(b) => b,
            Err(e) => { ctx.free_ssbo(&b_pos); return Err(e); }
        };
        let init_pos: Vec<f32> = (0..n).map(|i| 1.0 + ((i % 97) as f32) * 0.08).collect();
        let init_vel = vec![0.0f32; n];
        ctx.upload(&b_pos, &init_pos);
        ctx.upload(&b_vel, &init_vel);
        let push = PushPhysics { count: n as u32, steps: steps.clamp(1, 32) as u32, gravity, dt: 0.016 };
        let push_bytes = unsafe { std::slice::from_raw_parts(&push as *const _ as *const u8, std::mem::size_of::<PushPhysics>()) };
        let res = ctx.dispatch_once(PHYSICS_BURST_SPV, &[&b_pos, &b_vel], push_bytes, (n as u32).div_ceil(64));
        let avg_y = if res.is_ok() {
            let out: Vec<f32> = ctx.download(&b_pos, n);
            out.iter().sum::<f32>() / n as f32
        } else { 0.0 };
        ctx.free_ssbo(&b_pos);
        ctx.free_ssbo(&b_vel);
        res?;
        Ok((avg_y, t0.elapsed().as_micros() as u64))
    }

    pub fn run_sculpt_smooth_vulkan(mesh: &mut Mesh, factor: f32, iterations: usize) -> Result<(usize, u64), String> {
        let t0 = Instant::now();
        let n = mesh.vertices.len();
        if n < 3 || mesh.indices.len() < 3 {
            return Ok((n, 0));
        }
        let ctx = VkComputeCtx::new()?;
        let (pos, adj, spans) = pack_sculpt_smooth_buffers(mesh);
        let f = factor.clamp(0.05, 0.85);
        let iters = iterations.clamp(1, 6);

        let b_in = ctx.create_ssbo((n * 16) as u64)?;
        let b_out = ctx.create_ssbo((n * 16) as u64)?;
        let b_adj = ctx.create_ssbo((adj.len() * 4) as u64)?;
        let b_sp = ctx.create_ssbo((spans.len() * 8) as u64)?;
        ctx.upload(&b_in, &pos);
        ctx.upload(&b_adj, &adj);
        ctx.upload(&b_sp, &spans);

        let push = PushSmooth { count: n as u32, factor: f };
        let push_bytes = unsafe { std::slice::from_raw_parts(&push as *const _ as *const u8, std::mem::size_of::<PushSmooth>()) };
        let groups = (n as u32).div_ceil(64);
        let mut res = Ok(());
        for iter in 0..iters {
            res = if iter % 2 == 0 {
                ctx.dispatch_once(SCULPT_SMOOTH_SPV, &[&b_in, &b_out, &b_adj, &b_sp], push_bytes, groups)
            } else {
                ctx.dispatch_once(SCULPT_SMOOTH_SPV, &[&b_out, &b_in, &b_adj, &b_sp], push_bytes, groups)
            };
            if res.is_err() { break; }
        }
        if res.is_ok() {
            let final_buf = if iters % 2 == 1 { &b_out } else { &b_in };
            let smoothed: Vec<[f32; 4]> = ctx.download(final_buf, n);
            for (v, p) in mesh.vertices.iter_mut().zip(smoothed.iter()) {
                v.pos = [p[0], p[1], p[2]];
            }
            mesh.recompute_normals();
            mesh.bump_revision();
        }
        ctx.free_ssbo(&b_in);
        ctx.free_ssbo(&b_out);
        ctx.free_ssbo(&b_adj);
        ctx.free_ssbo(&b_sp);
        res?;
        Ok((n, t0.elapsed().as_micros() as u64))
    }

    pub fn run_vertex_ao_vulkan(mesh: &Mesh, radius: f32) -> Result<(Vec<[f32; 3]>, u64), String> {
        let t0 = Instant::now();
        let n = mesh.vertices.len();
        if n == 0 {
            return Ok((Vec::new(), 0));
        }
        let ctx = VkComputeCtx::new()?;
        let (pos, nrm, stride) = pack_vertex_ao_buffers(mesh);
        let b_pos = ctx.create_ssbo((n * 16) as u64)?;
        let b_nrm = ctx.create_ssbo((n * 16) as u64)?;
        let b_ao = ctx.create_ssbo((n * 4) as u64)?;
        ctx.upload(&b_pos, &pos);
        ctx.upload(&b_nrm, &nrm);
        let push = PushVertexAo { count: n as u32, stride, radius };
        let push_bytes = unsafe { std::slice::from_raw_parts(&push as *const _ as *const u8, std::mem::size_of::<PushVertexAo>()) };
        let res = ctx.dispatch_once(VERTEX_AO_SPV, &[&b_pos, &b_nrm, &b_ao], push_bytes, (n as u32).div_ceil(64));
        let colors = if res.is_ok() {
            let ao: Vec<f32> = ctx.download(&b_ao, n);
            ao.into_iter().map(|a| { let c = a.clamp(0.28, 1.0); [c, c, c] }).collect()
        } else {
            Vec::new()
        };
        ctx.free_ssbo(&b_pos);
        ctx.free_ssbo(&b_nrm);
        ctx.free_ssbo(&b_ao);
        res?;
        Ok((colors, t0.elapsed().as_micros() as u64))
    }
}

#[cfg(not(target_os = "android"))]
mod gpu {
    use crate::mesh::Mesh;

    pub fn run_physics_vulkan(_count: usize, _steps: usize, _gravity: f32) -> Result<(f32, u64), String> {
        Err("Vulkan GPU dispatch runs on Android builds (libvulkan.so)".to_string())
    }
    pub fn run_sculpt_smooth_vulkan(_mesh: &mut Mesh, _factor: f32, _iterations: usize) -> Result<(usize, u64), String> {
        Err("Vulkan GPU dispatch runs on Android builds (libvulkan.so)".to_string())
    }
    pub fn run_vertex_ao_vulkan(_mesh: &Mesh, _radius: f32) -> Result<(Vec<[f32; 3]>, u64), String> {
        Err("Vulkan GPU dispatch runs on Android builds (libvulkan.so)".to_string())
    }
}

pub fn dispatch_physics_spirv(count: usize, steps: usize, gravity: f32) -> Result<(f32, u64), String> {
    gpu::run_physics_vulkan(count, steps, gravity)
}

pub fn dispatch_sculpt_smooth_spirv(mesh: &mut Mesh, factor: f32, iterations: usize) -> Result<(usize, u64), String> {
    gpu::run_sculpt_smooth_vulkan(mesh, factor, iterations)
}

pub fn dispatch_vertex_ao_spirv(mesh: &Mesh, radius: f32) -> Result<(Vec<[f32; 3]>, u64), String> {
    gpu::run_vertex_ao_vulkan(mesh, radius)
}
