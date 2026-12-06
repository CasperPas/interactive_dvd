//! GLSL sources of the backdrop blur and the helper that builds them into
//! programs. GLSL 1.50 runs on every desktop context the player gets
//! (OpenGL 3.2 core on macOS, compatibility contexts elsewhere).

use glow::HasContext;

use crate::backdrop_blur::GlPassError;

/// One triangle covering the viewport; `v_uv` runs 0..1 over it.
const FULLSCREEN_VERTEX: &str = r"#version 150
out vec2 v_uv;
void main() {
    vec2 p = vec2(float((gl_VertexID << 1) & 2), float(gl_VertexID & 2));
    v_uv = p;
    gl_Position = vec4(p * 2.0 - 1.0, 0.0, 1.0);
}
";

/// One direction of a 9-tap Gaussian, folded into 5 linear samples.
const BLUR_FRAGMENT: &str = r"#version 150
uniform sampler2D u_tex;
uniform vec2 u_step;
in vec2 v_uv;
out vec4 o_colour;
void main() {
    vec4 c = texture(u_tex, v_uv) * 0.2270270270;
    c += texture(u_tex, v_uv + u_step * 1.3846153846) * 0.3162162162;
    c += texture(u_tex, v_uv - u_step * 1.3846153846) * 0.3162162162;
    c += texture(u_tex, v_uv + u_step * 3.2307692308) * 0.0702702703;
    c += texture(u_tex, v_uv - u_step * 3.2307692308) * 0.0702702703;
    o_colour = c;
}
";

/// Blurred backdrop under a tint, cut to a rounded rectangle (antialiased
/// edge); premultiplied output for egui's blend mode.
const COMPOSITE_FRAGMENT: &str = r"#version 150
uniform sampler2D u_tex;
uniform vec2 u_src_origin;
uniform vec2 u_src_size;
uniform vec2 u_rect_centre;
uniform vec2 u_rect_half;
uniform float u_corner;
uniform vec4 u_tint;
uniform float u_opacity;
out vec4 o_colour;
void main() {
    vec2 uv = (gl_FragCoord.xy - u_src_origin) / u_src_size;
    vec3 c = texture(u_tex, uv).rgb * (1.0 - u_tint.a) + u_tint.rgb;
    vec2 q = abs(gl_FragCoord.xy - u_rect_centre) - (u_rect_half - vec2(u_corner));
    float d = length(max(q, 0.0)) + min(max(q.x, q.y), 0.0) - u_corner;
    float a = clamp(0.5 - d, 0.0, 1.0) * u_opacity;
    o_colour = vec4(c * a, a);
}
";

/// The two programs of the pass.
#[derive(Debug, Clone, Copy)]
pub(crate) struct BlurPrograms {
    pub blur: glow::Program,
    pub composite: glow::Program,
}

impl BlurPrograms {
    pub fn new(gl: &glow::Context) -> Result<Self, GlPassError> {
        let blur = link(gl, FULLSCREEN_VERTEX, BLUR_FRAGMENT)?;
        match link(gl, FULLSCREEN_VERTEX, COMPOSITE_FRAGMENT) {
            Ok(composite) => Ok(Self { blur, composite }),
            Err(e) => {
                // SAFETY: `blur` was created on this context and is unused.
                unsafe { gl.delete_program(blur) };
                Err(e)
            }
        }
    }

    pub fn delete(self, gl: &glow::Context) {
        // SAFETY: both programs belong to this context and are deleted once.
        unsafe {
            gl.delete_program(self.blur);
            gl.delete_program(self.composite);
        }
    }
}

fn link(gl: &glow::Context, vertex: &str, fragment: &str) -> Result<glow::Program, GlPassError> {
    // SAFETY: plain object creation and queries on the caller's current
    // context; every object made here is deleted on the error paths.
    unsafe {
        let program = gl.create_program().map_err(GlPassError::Gl)?;
        let mut shaders = Vec::new();
        for (kind, source) in [
            (glow::VERTEX_SHADER, vertex),
            (glow::FRAGMENT_SHADER, fragment),
        ] {
            let shader = gl.create_shader(kind).map_err(GlPassError::Gl)?;
            gl.shader_source(shader, source);
            gl.compile_shader(shader);
            if !gl.get_shader_compile_status(shader) {
                let log = gl.get_shader_info_log(shader);
                gl.delete_shader(shader);
                for s in shaders {
                    gl.delete_shader(s);
                }
                gl.delete_program(program);
                return Err(GlPassError::Shader(log));
            }
            gl.attach_shader(program, shader);
            shaders.push(shader);
        }
        gl.link_program(program);
        for s in shaders {
            gl.detach_shader(program, s);
            gl.delete_shader(s);
        }
        if gl.get_program_link_status(program) {
            Ok(program)
        } else {
            let log = gl.get_program_info_log(program);
            gl.delete_program(program);
            Err(GlPassError::Shader(log))
        }
    }
}
