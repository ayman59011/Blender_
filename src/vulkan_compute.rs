//! v3.1.0: Embedded SPIR-V Vulkan Compute shaders + real Android `libvulkan.so`
//! `vkCreateComputePipelines` / `vkCmdDispatch` runtime executor (zero external crates).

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
        "SPIR-V embedded: physics={}B, smooth={}B, ao={}B",
        PHYSICS_BURST_SPV.len(),
        SCULPT_SMOOTH_SPV.len(),
        VERTEX_AO_SPV.len()
    )
}

#[cfg(target_os = "android")]
mod gpu {
    use super::PHYSICS_BURST_SPV;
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
    const VK_STRUCTURE_TYPE_COMPUTE_PIPELINE_CREATE_INFO: u32 = 29;
    const VK_STRUCTURE_TYPE_PIPELINE_LAYOUT_CREATE_INFO: u32 = 30;
    const VK_STRUCTURE_TYPE_DESCRIPTOR_SET_LAYOUT_CREATE_INFO: u32 = 32;
    const VK_STRUCTURE_TYPE_DESCRIPTOR_POOL_CREATE_INFO: u32 = 33;
    const VK_STRUCTURE_TYPE_DESCRIPTOR_SET_ALLOCATE_INFO: u32 = 34;
    const VK_STRUCTURE_TYPE_WRITE_DESCRIPTOR_SET: u32 = 35;
    const VK_STRUCTURE_TYPE_COMMAND_POOL_CREATE_INFO: u32 = 39;
    const VK_STRUCTURE_TYPE_COMMAND_BUFFER_ALLOCATE_INFO: u32 = 40;
    const VK_STRUCTURE_TYPE_COMMAND_BUFFER_BEGIN_INFO: u32 = 42;
    const VK_STRUCTURE_TYPE_PIPELINE_SHADER_STAGE_CREATE_INFO: u32 = 18;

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

    /// Dispatches `shaders/physics_burst.spv` directly on the Android device's Vulkan compute queue.
    /// Returns `Ok((avg_y, dispatch_us))` on success.
    pub fn run_physics_vulkan(count: usize, steps: usize, gravity: f32) -> Result<(f32, u64), String> {
        let t0 = Instant::now();
        let n = count.clamp(64, 16_384);
        let byte_size = (n * 4) as u64;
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
            let eng_n = CString::new("BMRS-v3.1").unwrap();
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
            let gdpa_p = li("vkGetDeviceProcAddr");
            let gdpa: extern "system" fn(*mut c_void, *const c_char) -> *mut c_void = std::mem::transmute(gdpa_p);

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

            let ld = |s: &str| gdpa(dev, CString::new(s).unwrap().as_ptr());
            let destroy_dev: extern "system" fn(*mut c_void, *const c_void) = std::mem::transmute(ld("vkDestroyDevice"));
            let get_queue: extern "system" fn(*mut c_void, u32, u32, *mut *mut c_void) = std::mem::transmute(ld("vkGetDeviceQueue"));
            let create_buf: extern "system" fn(*mut c_void, *const VkBufCI, *const c_void, *mut u64) -> i32 = std::mem::transmute(ld("vkCreateBuffer"));
            let destroy_buf: extern "system" fn(*mut c_void, u64, *const c_void) = std::mem::transmute(ld("vkDestroyBuffer"));
            let get_buf_req: extern "system" fn(*mut c_void, u64, *mut VkMemReq) = std::mem::transmute(ld("vkGetBufferMemoryRequirements"));
            let alloc_mem: extern "system" fn(*mut c_void, *const VkMemAllocInfo, *const c_void, *mut u64) -> i32 = std::mem::transmute(ld("vkAllocateMemory"));
            let free_mem: extern "system" fn(*mut c_void, u64, *const c_void) = std::mem::transmute(ld("vkFreeMemory"));
            let bind_buf: extern "system" fn(*mut c_void, u64, u64, u64) -> i32 = std::mem::transmute(ld("vkBindBufferMemory"));
            let map_mem: extern "system" fn(*mut c_void, u64, u64, u64, u32, *mut *mut c_void) -> i32 = std::mem::transmute(ld("vkMapMemory"));
            let unmap_mem: extern "system" fn(*mut c_void, u64) = std::mem::transmute(ld("vkUnmapMemory"));
            let create_sm: extern "system" fn(*mut c_void, *const VkShaderCI, *const c_void, *mut u64) -> i32 = std::mem::transmute(ld("vkCreateShaderModule"));
            let destroy_sm: extern "system" fn(*mut c_void, u64, *const c_void) = std::mem::transmute(ld("vkDestroyShaderModule"));
            let create_dsl: extern "system" fn(*mut c_void, *const VkDslCI, *const c_void, *mut u64) -> i32 = std::mem::transmute(ld("vkCreateDescriptorSetLayout"));
            let destroy_dsl: extern "system" fn(*mut c_void, u64, *const c_void) = std::mem::transmute(ld("vkDestroyDescriptorSetLayout"));
            let create_pl: extern "system" fn(*mut c_void, *const VkPipeLayoutCI, *const c_void, *mut u64) -> i32 = std::mem::transmute(ld("vkCreatePipelineLayout"));
            let destroy_pl: extern "system" fn(*mut c_void, u64, *const c_void) = std::mem::transmute(ld("vkDestroyPipelineLayout"));
            let create_cp: extern "system" fn(*mut c_void, u64, u32, *const VkCompPipeCI, *const c_void, *mut u64) -> i32 = std::mem::transmute(ld("vkCreateComputePipelines"));
            let destroy_pipe: extern "system" fn(*mut c_void, u64, *const c_void) = std::mem::transmute(ld("vkDestroyPipeline"));
            let create_dp: extern "system" fn(*mut c_void, *const VkDescPoolCI, *const c_void, *mut u64) -> i32 = std::mem::transmute(ld("vkCreateDescriptorPool"));
            let destroy_dp: extern "system" fn(*mut c_void, u64, *const c_void) = std::mem::transmute(ld("vkDestroyDescriptorPool"));
            let alloc_ds: extern "system" fn(*mut c_void, *const VkDescSetAI, *mut u64) -> i32 = std::mem::transmute(ld("vkAllocateDescriptorSets"));
            let update_ds: extern "system" fn(*mut c_void, u32, *const VkWriteDesc, u32, *const c_void) = std::mem::transmute(ld("vkUpdateDescriptorSets"));
            let create_cpool: extern "system" fn(*mut c_void, *const VkCmdPoolCI, *const c_void, *mut u64) -> i32 = std::mem::transmute(ld("vkCreateCommandPool"));
            let destroy_cpool: extern "system" fn(*mut c_void, u64, *const c_void) = std::mem::transmute(ld("vkDestroyCommandPool"));
            let alloc_cb: extern "system" fn(*mut c_void, *const VkCmdBufAI, *mut *mut c_void) -> i32 = std::mem::transmute(ld("vkAllocateCommandBuffers"));
            let begin_cb: extern "system" fn(*mut c_void, *const VkCmdBeginInfo) -> i32 = std::mem::transmute(ld("vkBeginCommandBuffer"));
            let end_cb: extern "system" fn(*mut c_void) -> i32 = std::mem::transmute(ld("vkEndCommandBuffer"));
            let cmd_bind_p: extern "system" fn(*mut c_void, u32, u64) = std::mem::transmute(ld("vkCmdBindPipeline"));
            let cmd_bind_ds: extern "system" fn(*mut c_void, u32, u64, u32, u32, *const u64, u32, *const u32) = std::mem::transmute(ld("vkCmdBindDescriptorSets"));
            let cmd_push: extern "system" fn(*mut c_void, u64, u32, u32, u32, *const c_void) = std::mem::transmute(ld("vkCmdPushConstants"));
            let cmd_dispatch: extern "system" fn(*mut c_void, u32, u32, u32) = std::mem::transmute(ld("vkCmdDispatch"));
            let queue_submit: extern "system" fn(*mut c_void, u32, *const VkSubmitInfo, u64) -> i32 = std::mem::transmute(ld("vkQueueSubmit"));
            let queue_wait: extern "system" fn(*mut c_void) -> i32 = std::mem::transmute(ld("vkQueueWaitIdle"));

            let mut queue: *mut c_void = ptr::null_mut();
            get_queue(dev, qf_idx, 0, &mut queue);

            let mut mprops: VkPhysMemProps = std::mem::zeroed();
            get_mem(phys, &mut mprops);
            let want_flags = VK_MEMORY_PROPERTY_HOST_VISIBLE_BIT | VK_MEMORY_PROPERTY_HOST_COHERENT_BIT;
            let find_mem = |bits: u32| -> Option<u32> {
                (0..mprops.type_count).find(|&i| (bits & (1 << i)) != 0 && (mprops.types[i as usize].props & want_flags) == want_flags)
            };

            let bci = VkBufCI { s_type: VK_STRUCTURE_TYPE_BUFFER_CREATE_INFO, p_next: ptr::null(), flags: 0, size: byte_size, usage: VK_BUFFER_USAGE_STORAGE_BUFFER_BIT, sharing: VK_SHARING_MODE_EXCLUSIVE, qfc: 0, qf: ptr::null() };
            let (mut b_pos, mut b_vel) = (0u64, 0u64);
            create_buf(dev, &bci, ptr::null(), &mut b_pos);
            create_buf(dev, &bci, ptr::null(), &mut b_vel);
            let (mut req_p, mut req_v): (VkMemReq, VkMemReq) = (std::mem::zeroed(), std::mem::zeroed());
            get_buf_req(dev, b_pos, &mut req_p);
            get_buf_req(dev, b_vel, &mut req_v);
            let (Some(mt_p), Some(mt_v)) = (find_mem(req_p.type_bits), find_mem(req_v.type_bits)) else {
                destroy_buf(dev, b_pos, ptr::null()); destroy_buf(dev, b_vel, ptr::null());
                destroy_dev(dev, ptr::null()); destroy_inst(inst, ptr::null()); dlclose(h);
                return Err("No host-visible memory type".to_string());
            };
            let (mut m_pos, mut m_vel) = (0u64, 0u64);
            alloc_mem(dev, &VkMemAllocInfo { s_type: VK_STRUCTURE_TYPE_MEMORY_ALLOCATE_INFO, p_next: ptr::null(), size: req_p.size, type_idx: mt_p }, ptr::null(), &mut m_pos);
            alloc_mem(dev, &VkMemAllocInfo { s_type: VK_STRUCTURE_TYPE_MEMORY_ALLOCATE_INFO, p_next: ptr::null(), size: req_v.size, type_idx: mt_v }, ptr::null(), &mut m_vel);
            bind_buf(dev, b_pos, m_pos, 0);
            bind_buf(dev, b_vel, m_vel, 0);

            // Upload initial particle heights
            let mut mapped: *mut c_void = ptr::null_mut();
            map_mem(dev, m_pos, 0, byte_size, 0, &mut mapped);
            let p_slice = std::slice::from_raw_parts_mut(mapped as *mut f32, n);
            for (i, y) in p_slice.iter_mut().enumerate() { *y = 1.0 + ((i % 97) as f32) * 0.08; }
            unmap_mem(dev, m_pos);
            map_mem(dev, m_vel, 0, byte_size, 0, &mut mapped);
            let v_slice = std::slice::from_raw_parts_mut(mapped as *mut f32, n);
            for v in v_slice.iter_mut() { *v = 0.0; }
            unmap_mem(dev, m_vel);

            // Align SPIR-V to u32 vec for strict alignment on arm64
            let words: Vec<u32> = PHYSICS_BURST_SPV.chunks_exact(4).map(|c| u32::from_le_bytes([c[0], c[1], c[2], c[3]])).collect();
            let mut sm = 0u64;
            let sm_rc = create_sm(dev, &VkShaderCI { s_type: VK_STRUCTURE_TYPE_SHADER_MODULE_CREATE_INFO, p_next: ptr::null(), flags: 0, code_size: words.len() * 4, code: words.as_ptr() }, ptr::null(), &mut sm);
            if sm_rc != VK_SUCCESS {
                free_mem(dev, m_pos, ptr::null()); free_mem(dev, m_vel, ptr::null());
                destroy_buf(dev, b_pos, ptr::null()); destroy_buf(dev, b_vel, ptr::null());
                destroy_dev(dev, ptr::null()); destroy_inst(inst, ptr::null()); dlclose(h);
                return Err(format!("vkCreateShaderModule failed ({sm_rc})"));
            }

            let bindings = [
                VkDslBinding { binding: 0, ty: VK_DESCRIPTOR_TYPE_STORAGE_BUFFER, count: 1, stage: VK_SHADER_STAGE_COMPUTE_BIT, imm: ptr::null() },
                VkDslBinding { binding: 1, ty: VK_DESCRIPTOR_TYPE_STORAGE_BUFFER, count: 1, stage: VK_SHADER_STAGE_COMPUTE_BIT, imm: ptr::null() },
            ];
            let mut dsl = 0u64;
            create_dsl(dev, &VkDslCI { s_type: VK_STRUCTURE_TYPE_DESCRIPTOR_SET_LAYOUT_CREATE_INFO, p_next: ptr::null(), flags: 0, bc: 2, b: bindings.as_ptr() }, ptr::null(), &mut dsl);
            let pr = VkPushRange { stage: VK_SHADER_STAGE_COMPUTE_BIT, offset: 0, size: 16 };
            let mut pl = 0u64;
            create_pl(dev, &VkPipeLayoutCI { s_type: VK_STRUCTURE_TYPE_PIPELINE_LAYOUT_CREATE_INFO, p_next: ptr::null(), flags: 0, set_c: 1, sets: &dsl, pr_c: 1, prs: &pr }, ptr::null(), &mut pl);
            let entry = CString::new("main").unwrap();
            let cpci = VkCompPipeCI {
                s_type: VK_STRUCTURE_TYPE_COMPUTE_PIPELINE_CREATE_INFO, p_next: ptr::null(), flags: 0,
                stage: VkStageCI { s_type: VK_STRUCTURE_TYPE_PIPELINE_SHADER_STAGE_CREATE_INFO, p_next: ptr::null(), flags: 0, stage: VK_SHADER_STAGE_COMPUTE_BIT, module: sm, name: entry.as_ptr(), spec: ptr::null() },
                layout: pl, base: 0, base_idx: -1,
            };
            let mut pipe = 0u64;
            let p_rc = create_cp(dev, 0, 1, &cpci, ptr::null(), &mut pipe);
            if p_rc != VK_SUCCESS {
                destroy_pl(dev, pl, ptr::null()); destroy_dsl(dev, dsl, ptr::null()); destroy_sm(dev, sm, ptr::null());
                free_mem(dev, m_pos, ptr::null()); free_mem(dev, m_vel, ptr::null());
                destroy_buf(dev, b_pos, ptr::null()); destroy_buf(dev, b_vel, ptr::null());
                destroy_dev(dev, ptr::null()); destroy_inst(inst, ptr::null()); dlclose(h);
                return Err(format!("vkCreateComputePipelines failed ({p_rc})"));
            }

            let ps = VkDescPoolSize { ty: VK_DESCRIPTOR_TYPE_STORAGE_BUFFER, count: 2 };
            let mut dp = 0u64;
            create_dp(dev, &VkDescPoolCI { s_type: VK_STRUCTURE_TYPE_DESCRIPTOR_POOL_CREATE_INFO, p_next: ptr::null(), flags: 0, max_sets: 1, psc: 1, ps: &ps }, ptr::null(), &mut dp);
            let mut ds = 0u64;
            alloc_ds(dev, &VkDescSetAI { s_type: VK_STRUCTURE_TYPE_DESCRIPTOR_SET_ALLOCATE_INFO, p_next: ptr::null(), pool: dp, count: 1, layouts: &dsl }, &mut ds);
            let bi0 = VkDescBufInfo { buffer: b_pos, offset: 0, range: byte_size };
            let bi1 = VkDescBufInfo { buffer: b_vel, offset: 0, range: byte_size };
            let writes = [
                VkWriteDesc { s_type: VK_STRUCTURE_TYPE_WRITE_DESCRIPTOR_SET, p_next: ptr::null(), dst: ds, binding: 0, elem: 0, count: 1, ty: VK_DESCRIPTOR_TYPE_STORAGE_BUFFER, img: ptr::null(), buf: &bi0, tex: ptr::null() },
                VkWriteDesc { s_type: VK_STRUCTURE_TYPE_WRITE_DESCRIPTOR_SET, p_next: ptr::null(), dst: ds, binding: 1, elem: 0, count: 1, ty: VK_DESCRIPTOR_TYPE_STORAGE_BUFFER, img: ptr::null(), buf: &bi1, tex: ptr::null() },
            ];
            update_ds(dev, 2, writes.as_ptr(), 0, ptr::null());

            let mut cpool = 0u64;
            create_cpool(dev, &VkCmdPoolCI { s_type: VK_STRUCTURE_TYPE_COMMAND_POOL_CREATE_INFO, p_next: ptr::null(), flags: VK_COMMAND_POOL_CREATE_RESET_COMMAND_BUFFER_BIT, qf: qf_idx }, ptr::null(), &mut cpool);
            let mut cb: *mut c_void = ptr::null_mut();
            alloc_cb(dev, &VkCmdBufAI { s_type: VK_STRUCTURE_TYPE_COMMAND_BUFFER_ALLOCATE_INFO, p_next: ptr::null(), pool: cpool, level: VK_COMMAND_BUFFER_LEVEL_PRIMARY, count: 1 }, &mut cb);
            begin_cb(cb, &VkCmdBeginInfo { s_type: VK_STRUCTURE_TYPE_COMMAND_BUFFER_BEGIN_INFO, p_next: ptr::null(), flags: 1, inherit: ptr::null() });
            cmd_bind_p(cb, VK_PIPELINE_BIND_POINT_COMPUTE, pipe);
            cmd_bind_ds(cb, VK_PIPELINE_BIND_POINT_COMPUTE, pl, 0, 1, &ds, 0, ptr::null());
            let push = PushPhysics { count: n as u32, steps: steps.clamp(1, 32) as u32, gravity, dt: 0.016 };
            cmd_push(cb, pl, VK_SHADER_STAGE_COMPUTE_BIT, 0, 16, &push as *const _ as *const c_void);
            cmd_dispatch(cb, (n as u32).div_ceil(64), 1, 1);
            end_cb(cb);

            let si = VkSubmitInfo { s_type: VK_STRUCTURE_TYPE_SUBMIT_INFO, p_next: ptr::null(), wc: 0, ws: ptr::null(), wstages: ptr::null(), cbc: 1, cbs: &cb, sc: 0, ss: ptr::null() };
            queue_submit(queue, 1, &si, 0);
            queue_wait(queue);

            map_mem(dev, m_pos, 0, byte_size, 0, &mut mapped);
            let out_s = std::slice::from_raw_parts(mapped as *const f32, n);
            let avg_y = out_s.iter().sum::<f32>() / n as f32;
            unmap_mem(dev, m_pos);

            destroy_cpool(dev, cpool, ptr::null());
            destroy_dp(dev, dp, ptr::null());
            destroy_pipe(dev, pipe, ptr::null());
            destroy_pl(dev, pl, ptr::null());
            destroy_dsl(dev, dsl, ptr::null());
            destroy_sm(dev, sm, ptr::null());
            free_mem(dev, m_pos, ptr::null());
            free_mem(dev, m_vel, ptr::null());
            destroy_buf(dev, b_pos, ptr::null());
            destroy_buf(dev, b_vel, ptr::null());
            destroy_dev(dev, ptr::null());
            destroy_inst(inst, ptr::null());
            dlclose(h);
            Ok((avg_y, t0.elapsed().as_micros() as u64))
        }
    }
}

#[cfg(not(target_os = "android"))]
mod gpu {
    pub fn run_physics_vulkan(_count: usize, _steps: usize, _gravity: f32) -> Result<(f32, u64), String> {
        Err("Vulkan GPU dispatch runs on Android builds (libvulkan.so)".to_string())
    }
}

pub fn dispatch_physics_spirv(count: usize, steps: usize, gravity: f32) -> Result<(f32, u64), String> {
    gpu::run_physics_vulkan(count, steps, gravity)
}
