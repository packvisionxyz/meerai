#include "game.h"

#include <math.h>
#include <stdio.h>
#include <string.h>

static Vec3 vec3_sub(Vec3 a, Vec3 b) {
    Vec3 r = { a.x - b.x, a.y - b.y, a.z - b.z };
    return r;
}

static float vec3_dot(Vec3 a, Vec3 b) {
    return a.x * b.x + a.y * b.y + a.z * b.z;
}

static Vec3 vec3_cross(Vec3 a, Vec3 b) {
    Vec3 r = {
        a.y * b.z - a.z * b.y,
        a.z * b.x - a.x * b.z,
        a.x * b.y - a.y * b.x
    };
    return r;
}

static Vec3 vec3_norm(Vec3 v) {
    float len = sqrtf(vec3_dot(v, v));
    if (len <= 1e-6f) {
        Vec3 up = { 0.0f, 1.0f, 0.0f };
        return up;
    }
    Vec3 r = { v.x / len, v.y / len, v.z / len };
    return r;
}

void game_init(GameState *state, unsigned int seed) {
    state->sim_time = 0.0f;
    state->camera_id = 0;
    state->quality_id = 1;
    state->seed = seed;
}

void game_step(GameState *state, float dt_sec) {
    if (dt_sec < 0.0f) {
        dt_sec = 0.0f;
    }
    if (dt_sec > 0.1f) {
        dt_sec = 0.1f;
    }
    state->sim_time += dt_sec;
}

void game_set_camera(GameState *state, const char *preset) {
    if (!preset || strcmp(preset, "hero") == 0) {
        state->camera_id = 0;
    } else if (strcmp(preset, "wide") == 0) {
        state->camera_id = 1;
    } else if (strcmp(preset, "closeup") == 0) {
        state->camera_id = 2;
    } else if (strcmp(preset, "overhead") == 0) {
        state->camera_id = 3;
    } else {
        state->camera_id = 0;
    }
}

void game_set_quality(GameState *state, const char *tier) {
    if (!tier || strcmp(tier, "med") == 0) {
        state->quality_id = 1;
    } else if (strcmp(tier, "low") == 0) {
        state->quality_id = 0;
    } else if (strcmp(tier, "high") == 0) {
        state->quality_id = 2;
    } else {
        state->quality_id = 1;
    }
}

const char *game_camera_name(const GameState *state) {
    switch (state->camera_id) {
        case 1: return "wide";
        case 2: return "closeup";
        case 3: return "overhead";
        default: return "hero";
    }
}

const char *game_quality_name(const GameState *state) {
    switch (state->quality_id) {
        case 0: return "low";
        case 2: return "high";
        default: return "med";
    }
}

CameraPreset game_active_camera(const GameState *state) {
    CameraPreset p;
    switch (state->camera_id) {
        case 1:
            p.pos = (Vec3){ 6.0f, 4.0f, 7.5f };
            p.target = (Vec3){ 0.0f, 0.2f, 0.0f };
            break;
        case 2:
            p.pos = (Vec3){ 1.6f, 1.2f, 2.0f };
            p.target = (Vec3){ 0.0f, 0.2f, 0.0f };
            break;
        case 3:
            p.pos = (Vec3){ 0.1f, 7.5f, 1.8f };
            p.target = (Vec3){ 0.0f, 0.0f, 0.0f };
            break;
        default:
            p.pos = (Vec3){ 2.8f, 1.9f, 3.6f };
            p.target = (Vec3){ 0.0f, 0.2f, 0.0f };
            break;
    }
    return p;
}

int game_format_state_json(const GameState *state, char *buf, size_t buf_len) {
    return snprintf(
        buf,
        buf_len,
        "{\"camera\":\"%s\",\"quality\":\"%s\",\"seed\":%u,\"timeSec\":%.4f}",
        game_camera_name(state),
        game_quality_name(state),
        state->seed,
        state->sim_time
    );
}

Mat4 mat4_identity(void) {
    Mat4 r;
    memset(r.m, 0, sizeof(r.m));
    r.m[0] = 1.0f;
    r.m[5] = 1.0f;
    r.m[10] = 1.0f;
    r.m[15] = 1.0f;
    return r;
}

Mat4 mat4_mul(Mat4 a, Mat4 b) {
    Mat4 r;
    int col, row, k;
    for (col = 0; col < 4; ++col) {
        for (row = 0; row < 4; ++row) {
            float sum = 0.0f;
            for (k = 0; k < 4; ++k) {
                sum += a.m[k * 4 + row] * b.m[col * 4 + k];
            }
            r.m[col * 4 + row] = sum;
        }
    }
    return r;
}

Mat4 mat4_perspective(float fov_rad, float aspect, float near_z, float far_z) {
    Mat4 r;
    float f = 1.0f / tanf(fov_rad * 0.5f);
    memset(r.m, 0, sizeof(r.m));
    r.m[0] = f / aspect;
    r.m[5] = f;
    r.m[10] = (far_z + near_z) / (near_z - far_z);
    r.m[11] = -1.0f;
    r.m[14] = (2.0f * far_z * near_z) / (near_z - far_z);
    return r;
}

Mat4 mat4_look_at(Vec3 eye, Vec3 center, Vec3 up) {
    Vec3 f = vec3_norm(vec3_sub(center, eye));
    Vec3 s = vec3_norm(vec3_cross(f, up));
    Vec3 u = vec3_cross(s, f);
    Mat4 r = mat4_identity();
    r.m[0] = s.x;  r.m[4] = s.y;  r.m[8]  = s.z;
    r.m[1] = u.x;  r.m[5] = u.y;  r.m[9]  = u.z;
    r.m[2] = -f.x; r.m[6] = -f.y; r.m[10] = -f.z;
    r.m[12] = -vec3_dot(s, eye);
    r.m[13] = -vec3_dot(u, eye);
    r.m[14] = vec3_dot(f, eye);
    return r;
}

Mat4 mat4_rotation_y(float angle_rad) {
    Mat4 r = mat4_identity();
    float c = cosf(angle_rad);
    float s = sinf(angle_rad);
    r.m[0] = c;
    r.m[2] = -s;
    r.m[8] = s;
    r.m[10] = c;
    return r;
}

Mat4 mat4_translation(float x, float y, float z) {
    Mat4 r = mat4_identity();
    r.m[12] = x;
    r.m[13] = y;
    r.m[14] = z;
    return r;
}
