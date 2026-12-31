#version 300 es
precision highp float;

layout(location = 0) in vec3 a_position;
layout(location = 1) in vec3 a_normal;

uniform mat4 u_mvp;
uniform mat4 u_model;

out vec3 v_world_normal;

void main() {
    v_world_normal = normalize((u_model * vec4(a_normal, 0.0)).xyz);
    gl_Position = u_mvp * vec4(a_position, 1.0);
}
