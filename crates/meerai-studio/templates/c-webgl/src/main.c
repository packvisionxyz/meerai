#include "game.h"

#include <math.h>
#include <stdio.h>
#include <string.h>

static GameState g_state;
static char g_state_json[256];

#ifdef __EMSCRIPTEN__
#include <GLES3/gl3.h>
#include <emscripten/emscripten.h>
#include <emscripten/html5.h>

static GLuint g_program = 0;
static GLuint g_vao = 0;
static GLint g_loc_mvp = -1;
static GLint g_loc_model = -1;
static GLint g_loc_light = -1;
static GLint g_loc_color = -1;
static int g_width = 1280;
static int g_height = 720;
static double g_last_ms = 0.0;

static const char *VERT_SRC =
    "#version 300 es\n"
    "precision highp float;\n"
    "layout(location=0) in vec3 a_position;\n"
    "layout(location=1) in vec3 a_normal;\n"
    "uniform mat4 u_mvp;\n"
    "uniform mat4 u_model;\n"
    "out vec3 v_world_normal;\n"
    "void main() {\n"
    "  v_world_normal = normalize((u_model * vec4(a_normal, 0.0)).xyz);\n"
    "  gl_Position = u_mvp * vec4(a_position, 1.0);\n"
    "}\n";

static const char *FRAG_SRC =
    "#version 300 es\n"
    "precision highp float;\n"
    "in vec3 v_world_normal;\n"
    "uniform vec3 u_light_dir;\n"
    "uniform vec3 u_base_color;\n"
    "out vec4 frag_color;\n"
    "void main() {\n"
    "  vec3 n = normalize(v_world_normal);\n"
    "  vec3 l = normalize(u_light_dir);\n"
    "  float ndotl = max(dot(n, l), 0.0);\n"
    "  vec3 hemi = mix(vec3(0.10, 0.12, 0.18), vec3(0.85, 0.90, 1.0), n.y * 0.5 + 0.5);\n"
    "  float rim = pow(clamp(1.0 - max(n.z, 0.0), 0.0, 1.0), 3.0) * 0.32;\n"
    "  vec3 lit = u_base_color * (hemi * 0.42 + vec3(1.0, 0.96, 0.90) * ndotl * 0.88)"
    "    + vec3(0.43, 0.66, 1.0) * rim;\n"
    "  vec3 mapped = lit / (lit + vec3(1.0));\n"
    "  frag_color = vec4(pow(mapped, vec3(1.0 / 2.2)), 1.0);\n"
    "}\n";

static GLuint compile_shader(GLenum type, const char *src) {
    GLuint s = glCreateShader(type);
    glShaderSource(s, 1, &src, NULL);
    glCompileShader(s);
    return s;
}

static void init_gl(void) {
    static const float verts[] = {
         0.0f,  1.0f,  0.0f,   0.577f,  0.577f,  0.577f,
         0.0f,  0.0f,  1.0f,   0.577f,  0.577f,  0.577f,
         1.0f,  0.0f,  0.0f,   0.577f,  0.577f,  0.577f,
         0.0f,  1.0f,  0.0f,   0.577f,  0.577f, -0.577f,
         1.0f,  0.0f,  0.0f,   0.577f,  0.577f, -0.577f,
         0.0f,  0.0f, -1.0f,   0.577f,  0.577f, -0.577f,
         0.0f,  1.0f,  0.0f,  -0.577f,  0.577f, -0.577f,
         0.0f,  0.0f, -1.0f,  -0.577f,  0.577f, -0.577f,
        -1.0f,  0.0f,  0.0f,  -0.577f,  0.577f, -0.577f,
         0.0f,  1.0f,  0.0f,  -0.577f,  0.577f,  0.577f,
        -1.0f,  0.0f,  0.0f,  -0.577f,  0.577f,  0.577f,
         0.0f,  0.0f,  1.0f,  -0.577f,  0.577f,  0.577f,
         0.0f, -1.0f,  0.0f,   0.577f, -0.577f,  0.577f,
         1.0f,  0.0f,  0.0f,   0.577f, -0.577f,  0.577f,
         0.0f,  0.0f,  1.0f,   0.577f, -0.577f,  0.577f,
         0.0f, -1.0f,  0.0f,   0.577f, -0.577f, -0.577f,
         0.0f,  0.0f, -1.0f,   0.577f, -0.577f, -0.577f,
         1.0f,  0.0f,  0.0f,   0.577f, -0.577f, -0.577f,
         0.0f, -1.0f,  0.0f,  -0.577f, -0.577f, -0.577f,
        -1.0f,  0.0f,  0.0f,  -0.577f, -0.577f, -0.577f,
         0.0f,  0.0f, -1.0f,  -0.577f, -0.577f, -0.577f,
         0.0f, -1.0f,  0.0f,  -0.577f, -0.577f,  0.577f,
         0.0f,  0.0f,  1.0f,  -0.577f, -0.577f,  0.577f,
        -1.0f,  0.0f,  0.0f,  -0.577f, -0.577f,  0.577f
    };
    GLuint vs = compile_shader(GL_VERTEX_SHADER, VERT_SRC);
    GLuint fs = compile_shader(GL_FRAGMENT_SHADER, FRAG_SRC);
    GLuint vbo = 0;

    g_program = glCreateProgram();
    glAttachShader(g_program, vs);
    glAttachShader(g_program, fs);
    glLinkProgram(g_program);
    glDeleteShader(vs);
    glDeleteShader(fs);

    g_loc_mvp = glGetUniformLocation(g_program, "u_mvp");
    g_loc_model = glGetUniformLocation(g_program, "u_model");
    g_loc_light = glGetUniformLocation(g_program, "u_light_dir");
    g_loc_color = glGetUniformLocation(g_program, "u_base_color");

    glGenVertexArrays(1, &g_vao);
    glBindVertexArray(g_vao);
    glGenBuffers(1, &vbo);
    glBindBuffer(GL_ARRAY_BUFFER, vbo);
    glBufferData(GL_ARRAY_BUFFER, sizeof(verts), verts, GL_STATIC_DRAW);
    glEnableVertexAttribArray(0);
    glVertexAttribPointer(0, 3, GL_FLOAT, GL_FALSE, 6 * sizeof(float), (void *)0);
    glEnableVertexAttribArray(1);
    glVertexAttribPointer(1, 3, GL_FLOAT, GL_FALSE, 6 * sizeof(float), (void *)(3 * sizeof(float)));
    glEnable(GL_DEPTH_TEST);
    glEnable(GL_CULL_FACE);
}

static EM_BOOL frame_tick(double time_ms, void *user_data) {
    (void)user_data;
    if (g_last_ms > 0.0) {
        game_step(&g_state, (float)((time_ms - g_last_ms) / 1000.0));
    }
    g_last_ms = time_ms;

    emscripten_get_canvas_element_size("#canvas", &g_width, &g_height);
    if (g_width < 1) g_width = 1;
    if (g_height < 1) g_height = 1;
    glViewport(0, 0, g_width, g_height);
    glClearColor(0.055f, 0.063f, 0.078f, 1.0f);
    glClear(GL_COLOR_BUFFER_BIT | GL_DEPTH_BUFFER_BIT);

    CameraPreset cam = game_active_camera(&g_state);
    float aspect = (float)g_width / (float)g_height;
    Mat4 proj = mat4_perspective(0.87266f, aspect, 0.1f, 100.0f);
    Mat4 view = mat4_look_at(cam.pos, cam.target, (Vec3){ 0.0f, 1.0f, 0.0f });
    Mat4 model = mat4_mul(
        mat4_translation(0.0f, 0.2f + sinf(g_state.sim_time * 2.0f) * 0.08f, 0.0f),
        mat4_rotation_y(g_state.sim_time * 0.7f)
    );
    Mat4 mvp = mat4_mul(proj, mat4_mul(view, model));

    glUseProgram(g_program);
    glUniformMatrix4fv(g_loc_mvp, 1, GL_FALSE, mvp.m);
    glUniformMatrix4fv(g_loc_model, 1, GL_FALSE, model.m);
    glUniform3f(g_loc_light, 0.6f, 0.9f, 0.5f);
    glUniform3f(g_loc_color, 0.43f, 0.66f, 1.0f);
    glBindVertexArray(g_vao);
    glDrawArrays(GL_TRIANGLES, 0, 24);
    return EM_TRUE;
}

EMSCRIPTEN_KEEPALIVE void studio_set_camera(const char *preset) {
    game_set_camera(&g_state, preset);
}

EMSCRIPTEN_KEEPALIVE void studio_set_quality(const char *tier) {
    game_set_quality(&g_state, tier);
}

EMSCRIPTEN_KEEPALIVE void studio_step(float dt_sec) {
    game_step(&g_state, dt_sec);
}

EMSCRIPTEN_KEEPALIVE const char *studio_get_state_json(void) {
    game_format_state_json(&g_state, g_state_json, sizeof(g_state_json));
    return g_state_json;
}

int main(void) {
    EmscriptenWebGLContextAttributes attrs;
    emscripten_webgl_init_context_attributes(&attrs);
    attrs.majorVersion = 2;
    attrs.minorVersion = 0;
    EMSCRIPTEN_WEBGL_CONTEXT_HANDLE ctx = emscripten_webgl_create_context("#canvas", &attrs);
    emscripten_webgl_make_context_current(ctx);
    game_init(&g_state, 42);
    init_gl();
    emscripten_request_animation_frame_loop(frame_tick, NULL);
    return 0;
}
#else
int main(void) {
    game_init(&g_state, 42);
    game_step(&g_state, 1.0f / 60.0f);
    game_format_state_json(&g_state, g_state_json, sizeof(g_state_json));
    printf("{{project_name}} headless tick: %s\n", g_state_json);
    puts("Build for WebGL2 browser preview with: just web (requires emcc)");
    return 0;
}
#endif
