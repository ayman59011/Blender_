#![allow(dead_code, non_snake_case, clippy::upper_case_acronyms)]

#[cfg(target_os = "android")]
pub mod raw {
    use std::ffi::{c_char, c_float, c_int, c_uint, c_void};

    pub type GLenum = c_uint;
    pub type GLuint = c_uint;
    pub type GLint = c_int;
    pub type GLsizei = c_int;
    pub type GLboolean = u8;
    pub type GLbitfield = c_uint;
    pub type GLfloat = c_float;
    pub type GLchar = c_char;
    pub type GLsizeiptr = isize;

    pub const GL_COLOR_BUFFER_BIT: GLbitfield = 0x0000_4000;
    pub const GL_DEPTH_BUFFER_BIT: GLbitfield = 0x0000_0100;
    pub const GL_FALSE: GLboolean = 0;
    pub const GL_TRUE: GLboolean = 1;

    pub const GL_LINES: GLenum = 0x0001;
    pub const GL_TRIANGLES: GLenum = 0x0004;

    pub const GL_ARRAY_BUFFER: GLenum = 0x8892;
    pub const GL_ELEMENT_ARRAY_BUFFER: GLenum = 0x8893;
    pub const GL_STATIC_DRAW: GLenum = 0x88E4;
    pub const GL_DYNAMIC_DRAW: GLenum = 0x88E8;

    pub const GL_FLOAT: GLenum = 0x1406;
    pub const GL_UNSIGNED_INT: GLenum = 0x1405;

    pub const GL_VERTEX_SHADER: GLenum = 0x8B31;
    pub const GL_FRAGMENT_SHADER: GLenum = 0x8B30;
    pub const GL_COMPILE_STATUS: GLenum = 0x8B81;
    pub const GL_LINK_STATUS: GLenum = 0x8B82;

    pub const GL_DEPTH_TEST: GLenum = 0x0B71;
    pub const GL_LEQUAL: GLenum = 0x0203;
    pub const GL_LESS: GLenum = 0x0201;
    pub const GL_CULL_FACE: GLenum = 0x0B44;
    pub const GL_BACK: GLenum = 0x0405;
    pub const GL_FRONT: GLenum = 0x0404;
    pub const GL_BLEND: GLenum = 0x0BE2;
    pub const GL_SRC_ALPHA: GLenum = 0x0302;
    pub const GL_ONE_MINUS_SRC_ALPHA: GLenum = 0x0303;
    pub const GL_POLYGON_OFFSET_FILL: GLenum = 0x8037;

    pub const GL_TEXTURE_2D: GLenum = 0x0DE1;
    pub const GL_TEXTURE0: GLenum = 0x84C0;
    pub const GL_RGBA: GLenum = 0x1908;
    pub const GL_UNSIGNED_BYTE: GLenum = 0x1401;
    pub const GL_TEXTURE_MIN_FILTER: GLenum = 0x2801;
    pub const GL_TEXTURE_MAG_FILTER: GLenum = 0x2800;
    pub const GL_TEXTURE_WRAP_S: GLenum = 0x2802;
    pub const GL_TEXTURE_WRAP_T: GLenum = 0x2803;
    pub const GL_NEAREST: GLenum = 0x2600;
    pub const GL_LINEAR: GLenum = 0x2601;
    pub const GL_REPEAT: GLenum = 0x2901;
    pub const GL_CLAMP_TO_EDGE: GLenum = 0x812F;
    pub const GL_UNPACK_ALIGNMENT: GLenum = 0x0CF5;
    pub const GL_FRAMEBUFFER: GLenum = 0x8D40;
    pub const GL_COLOR_ATTACHMENT0: GLenum = 0x8CE0;
    pub const GL_DEPTH_ATTACHMENT: GLenum = 0x8D00;
    pub const GL_FRAMEBUFFER_COMPLETE: GLenum = 0x8CD5;
    pub const GL_DEPTH_COMPONENT: GLenum = 0x1902;
    pub const GL_DEPTH_COMPONENT24: GLenum = 0x81A6;
    pub const GL_NONE: GLenum = 0;
    pub const GL_LINEAR_MIPMAP_LINEAR: GLenum = 0x2703;
    pub const GL_ONE: GLenum = 1;
    pub const GL_TEXTURE1: GLenum = 0x84C1;
    pub const GL_TEXTURE2: GLenum = 0x84C2;
    pub const GL_TEXTURE3: GLenum = 0x84C3;

    #[link(name = "GLESv3")]
    extern "C" {
        pub fn glViewport(x: GLint, y: GLint, width: GLsizei, height: GLsizei);
        pub fn glClearColor(r: GLfloat, g: GLfloat, b: GLfloat, a: GLfloat);
        pub fn glClear(mask: GLbitfield);
        pub fn glEnable(cap: GLenum);
        pub fn glDisable(cap: GLenum);
        pub fn glDepthFunc(func: GLenum);
        pub fn glDepthMask(flag: GLboolean);
        pub fn glColorMask(r: GLboolean, g: GLboolean, b: GLboolean, a: GLboolean);
        pub fn glCullFace(mode: GLenum);
        pub fn glBlendFunc(sfactor: GLenum, dfactor: GLenum);
        pub fn glLineWidth(width: GLfloat);
        pub fn glPolygonOffset(factor: GLfloat, units: GLfloat);
        pub fn glPixelStorei(pname: GLenum, param: GLint);

        pub fn glCreateShader(shader_type: GLenum) -> GLuint;
        pub fn glShaderSource(shader: GLuint, count: GLsizei, string: *const *const GLchar, length: *const GLint);
        pub fn glCompileShader(shader: GLuint);
        pub fn glGetShaderiv(shader: GLuint, pname: GLenum, params: *mut GLint);
        pub fn glGetShaderInfoLog(shader: GLuint, buf_size: GLsizei, length: *mut GLsizei, info_log: *mut GLchar);
        pub fn glDeleteShader(shader: GLuint);

        pub fn glCreateProgram() -> GLuint;
        pub fn glAttachShader(program: GLuint, shader: GLuint);
        pub fn glLinkProgram(program: GLuint);
        pub fn glGetProgramiv(program: GLuint, pname: GLenum, params: *mut GLint);
        pub fn glGetProgramInfoLog(program: GLuint, buf_size: GLsizei, length: *mut GLsizei, info_log: *mut GLchar);
        pub fn glUseProgram(program: GLuint);
        pub fn glDeleteProgram(program: GLuint);

        pub fn glGetUniformLocation(program: GLuint, name: *const GLchar) -> GLint;
        pub fn glUniform1i(location: GLint, v0: GLint);
        pub fn glUniform1f(location: GLint, v0: GLfloat);
        pub fn glUniform2f(location: GLint, v0: GLfloat, v1: GLfloat);
        pub fn glUniform3f(location: GLint, v0: GLfloat, v1: GLfloat, v2: GLfloat);
        pub fn glUniform4f(location: GLint, v0: GLfloat, v1: GLfloat, v2: GLfloat, v3: GLfloat);
        pub fn glUniform3fv(location: GLint, count: GLsizei, value: *const GLfloat);
        pub fn glUniform4fv(location: GLint, count: GLsizei, value: *const GLfloat);
        pub fn glUniformMatrix3fv(location: GLint, count: GLsizei, transpose: GLboolean, value: *const GLfloat);
        pub fn glUniformMatrix4fv(location: GLint, count: GLsizei, transpose: GLboolean, value: *const GLfloat);

        pub fn glGenBuffers(n: GLsizei, buffers: *mut GLuint);
        pub fn glBindBuffer(target: GLenum, buffer: GLuint);
        pub fn glBufferData(target: GLenum, size: GLsizeiptr, data: *const c_void, usage: GLenum);
        pub fn glDeleteBuffers(n: GLsizei, buffers: *const GLuint);

        pub fn glGenFramebuffers(n: GLsizei, framebuffers: *mut GLuint);
        pub fn glDeleteFramebuffers(n: GLsizei, framebuffers: *const GLuint);
        pub fn glBindFramebuffer(target: GLenum, framebuffer: GLuint);
        pub fn glFramebufferTexture2D(
            target: GLenum,
            attachment: GLenum,
            textarget: GLenum,
            texture: GLuint,
            level: GLint,
        );
        pub fn glCheckFramebufferStatus(target: GLenum) -> GLenum;
        pub fn glDrawBuffers(n: GLsizei, bufs: *const GLenum);

        pub fn glGenTextures(n: GLsizei, textures: *mut GLuint);
        pub fn glDeleteTextures(n: GLsizei, textures: *const GLuint);
        pub fn glBindTexture(target: GLenum, texture: GLuint);
        pub fn glActiveTexture(texture: GLenum);
        pub fn glGenerateMipmap(target: GLenum);
        pub fn glTexParameteri(target: GLenum, pname: GLenum, param: GLint);
        pub fn glTexImage2D(
            target: GLenum,
            level: GLint,
            internalformat: GLint,
            width: GLsizei,
            height: GLsizei,
            border: GLint,
            format: GLenum,
            type_: GLenum,
            pixels: *const c_void,
        );
        pub fn glTexSubImage2D(
            target: GLenum,
            level: GLint,
            xoffset: GLint,
            yoffset: GLint,
            width: GLsizei,
            height: GLsizei,
            format: GLenum,
            type_: GLenum,
            pixels: *const c_void,
        );

        pub fn glGenVertexArrays(n: GLsizei, arrays: *mut GLuint);
        pub fn glBindVertexArray(array: GLuint);
        pub fn glDeleteVertexArrays(n: GLsizei, arrays: *const GLuint);

        pub fn glEnableVertexAttribArray(index: GLuint);
        pub fn glDisableVertexAttribArray(index: GLuint);
        pub fn glVertexAttrib3f(index: GLuint, x: GLfloat, y: GLfloat, z: GLfloat);
        pub fn glVertexAttribPointer(
            index: GLuint,
            size: GLint,
            type_: GLenum,
            normalized: GLboolean,
            stride: GLsizei,
            pointer: *const c_void,
        );

        pub fn glDrawArrays(mode: GLenum, first: GLint, count: GLsizei);
        pub fn glDrawElements(mode: GLenum, count: GLsizei, type_: GLenum, indices: *const c_void);
        pub fn glVertexAttribDivisor(index: GLuint, divisor: GLuint);
        pub fn glDrawElementsInstanced(
            mode: GLenum,
            count: GLsizei,
            type_: GLenum,
            indices: *const c_void,
            instancecount: GLsizei,
        );
    }

    #[link(name = "log")]
    extern "C" {
        pub fn __android_log_write(prio: c_int, tag: *const c_char, text: *const c_char) -> c_int;
    }

    pub fn log_info(msg: &str) {
        if let (Ok(tag), Ok(text)) = (std::ffi::CString::new("BlenderRS"), std::ffi::CString::new(msg)) {
            unsafe {
                __android_log_write(4, tag.as_ptr(), text.as_ptr());
            }
        }
    }

    pub fn log_error(msg: &str) {
        if let (Ok(tag), Ok(text)) = (std::ffi::CString::new("BlenderRS"), std::ffi::CString::new(msg)) {
            unsafe {
                __android_log_write(6, tag.as_ptr(), text.as_ptr());
            }
        }
    }
}
