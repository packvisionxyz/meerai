#include "game.h"

#include <assert.h>
#include <math.h>
#include <stdio.h>
#include <string.h>

int main(void) {
    GameState s;
    char json[256];
    Mat4 id = mat4_identity();
    Mat4 p = mat4_perspective(0.87266f, 16.0f / 9.0f, 0.1f, 100.0f);
    Mat4 out = mat4_mul(p, id);

    game_init(&s, 42);
    game_step(&s, 0.5f);
    assert(fabsf(s.sim_time - 0.1f) < 1e-5f);

    game_set_camera(&s, "overhead");
    assert(strcmp(game_camera_name(&s), "overhead") == 0);

    game_set_quality(&s, "high");
    assert(strcmp(game_quality_name(&s), "high") == 0);

    assert(game_format_state_json(&s, json, sizeof(json)) > 0);
    assert(strstr(json, "\"camera\":\"overhead\"") != NULL);
    assert(strstr(json, "\"quality\":\"high\"") != NULL);
    assert(fabsf(out.m[0] - p.m[0]) < 1e-6f);

    puts("game_test passed");
    return 0;
}
