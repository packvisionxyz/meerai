#ifndef STUDIO_GAME_H
#define STUDIO_GAME_H

#include <stddef.h>

typedef struct {
    float x;
    float y;
    float z;
} Vec3;

typedef struct {
    float m[16];
} Mat4;

typedef struct {
    Vec3 pos;
    Vec3 target;
} CameraPreset;

typedef struct {
    float sim_time;
    int camera_id;
    int quality_id;
    unsigned int seed;
} GameState;

void game_init(GameState *state, unsigned int seed);
void game_step(GameState *state, float dt_sec);
void game_set_camera(GameState *state, const char *preset);
void game_set_quality(GameState *state, const char *tier);
const char *game_camera_name(const GameState *state);
const char *game_quality_name(const GameState *state);
CameraPreset game_active_camera(const GameState *state);
int game_format_state_json(const GameState *state, char *buf, size_t buf_len);

Mat4 mat4_identity(void);
Mat4 mat4_mul(Mat4 a, Mat4 b);
Mat4 mat4_perspective(float fov_rad, float aspect, float near_z, float far_z);
Mat4 mat4_look_at(Vec3 eye, Vec3 center, Vec3 up);
Mat4 mat4_rotation_y(float angle_rad);
Mat4 mat4_translation(float x, float y, float z);

#endif
