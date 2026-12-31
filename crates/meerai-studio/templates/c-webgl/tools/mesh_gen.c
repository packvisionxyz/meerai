#include <math.h>
#include <stdint.h>
#include <stdio.h>
#include <stdlib.h>
#include <string.h>

#ifndef M_PI
#define M_PI 3.14159265358979323846
#endif

typedef struct {
    float *pos;
    float *norm;
    uint32_t *idx;
    size_t v_count;
    size_t v_cap;
    size_t i_count;
    size_t i_cap;
} Mesh;

static void mesh_reserve_v(Mesh *m, size_t extra) {
    if (m->v_count + extra > m->v_cap) {
        size_t cap = m->v_cap ? m->v_cap * 2 : 256;
        while (cap < m->v_count + extra) cap *= 2;
        m->pos = (float *)realloc(m->pos, cap * 3 * sizeof(float));
        m->norm = (float *)realloc(m->norm, cap * 3 * sizeof(float));
        m->v_cap = cap;
    }
}

static void mesh_reserve_i(Mesh *m, size_t extra) {
    if (m->i_count + extra > m->i_cap) {
        size_t cap = m->i_cap ? m->i_cap * 2 : 512;
        while (cap < m->i_count + extra) cap *= 2;
        m->idx = (uint32_t *)realloc(m->idx, cap * sizeof(uint32_t));
        m->i_cap = cap;
    }
}

static uint32_t push_vert(Mesh *m, float x, float y, float z, float nx, float ny, float nz) {
    uint32_t id = (uint32_t)m->v_count;
    mesh_reserve_v(m, 1);
    m->pos[id * 3 + 0] = x;
    m->pos[id * 3 + 1] = y;
    m->pos[id * 3 + 2] = z;
    m->norm[id * 3 + 0] = nx;
    m->norm[id * 3 + 1] = ny;
    m->norm[id * 3 + 2] = nz;
    m->v_count++;
    return id;
}

static void push_tri(Mesh *m, uint32_t a, uint32_t b, uint32_t c) {
    mesh_reserve_i(m, 3);
    m->idx[m->i_count++] = a;
    m->idx[m->i_count++] = b;
    m->idx[m->i_count++] = c;
}

static void add_box(Mesh *m, float cx, float cy, float cz, float hx, float hy, float hz) {
    static const float corners[6][4][3] = {
        {{-1,-1, 1},{ 1,-1, 1},{ 1, 1, 1},{-1, 1, 1}},
        {{ 1,-1,-1},{-1,-1,-1},{-1, 1,-1},{ 1, 1,-1}},
        {{ 1,-1, 1},{ 1,-1,-1},{ 1, 1,-1},{ 1, 1, 1}},
        {{-1,-1,-1},{-1,-1, 1},{-1, 1, 1},{-1, 1,-1}},
        {{-1, 1, 1},{ 1, 1, 1},{ 1, 1,-1},{-1, 1,-1}},
        {{-1,-1,-1},{ 1,-1,-1},{ 1,-1, 1},{-1,-1, 1}}
    };
    static const float normals[6][3] = {
        {0,0,1},{0,0,-1},{1,0,0},{-1,0,0},{0,1,0},{0,-1,0}
    };
    int f, c;
    for (f = 0; f < 6; ++f) {
        uint32_t base = (uint32_t)m->v_count;
        for (c = 0; c < 4; ++c) {
            push_vert(
                m,
                cx + corners[f][c][0] * hx,
                cy + corners[f][c][1] * hy,
                cz + corners[f][c][2] * hz,
                normals[f][0], normals[f][1], normals[f][2]
            );
        }
        push_tri(m, base, base + 1, base + 2);
        push_tri(m, base, base + 2, base + 3);
    }
}

static void add_uv_sphere(Mesh *m, float cx, float cy, float cz, float r, unsigned stacks, unsigned slices) {
    uint32_t base = (uint32_t)m->v_count;
    unsigned i, j;
    unsigned row = slices + 1;
    for (i = 0; i <= stacks; ++i) {
        double phi = ((double)i / (double)stacks) * M_PI;
        double sp = sin(phi), cp = cos(phi);
        for (j = 0; j <= slices; ++j) {
            double theta = ((double)j / (double)slices) * 2.0 * M_PI;
            float nx = (float)(sp * cos(theta));
            float ny = (float)cp;
            float nz = (float)(sp * sin(theta));
            push_vert(m, cx + nx * r, cy + ny * r, cz + nz * r, nx, ny, nz);
        }
    }
    for (i = 0; i < stacks; ++i) {
        for (j = 0; j < slices; ++j) {
            uint32_t a = base + i * row + j;
            uint32_t b = a + row;
            uint32_t c = b + 1;
            uint32_t d = a + 1;
            if (i > 0) push_tri(m, a, b, d);
            if (i < stacks - 1) push_tri(m, d, b, c);
        }
    }
}

static void write_u32_le(FILE *fp, uint32_t v) {
    unsigned char b[4] = {
        (unsigned char)(v & 0xffu),
        (unsigned char)((v >> 8) & 0xffu),
        (unsigned char)((v >> 16) & 0xffu),
        (unsigned char)((v >> 24) & 0xffu)
    };
    fwrite(b, 1, 4, fp);
}

static int write_glb(const Mesh *m, const char *path, const char *name) {
    float min_p[3] = { 1e30f, 1e30f, 1e30f };
    float max_p[3] = { -1e30f, -1e30f, -1e30f };
    size_t i;
    char json[1024];
    int json_len, json_pad, bin_pad;
    uint32_t pos_len, norm_len, idx_len, bin_len, total_len;
    FILE *fp;

    for (i = 0; i < m->v_count; ++i) {
        int k;
        for (k = 0; k < 3; ++k) {
            float v = m->pos[i * 3 + k];
            if (v < min_p[k]) min_p[k] = v;
            if (v > max_p[k]) max_p[k] = v;
        }
    }
    pos_len = (uint32_t)(m->v_count * 3 * sizeof(float));
    norm_len = pos_len;
    idx_len = (uint32_t)(m->i_count * sizeof(uint32_t));
    bin_len = pos_len + norm_len + idx_len;
    bin_pad = (int)((4 - (bin_len % 4)) % 4);
    bin_len += (uint32_t)bin_pad;

    json_len = snprintf(
        json, sizeof(json),
        "{\"asset\":{\"version\":\"2.0\",\"generator\":\"c_mesh_gen\"},"
        "\"scene\":0,\"scenes\":[{\"nodes\":[0]}],"
        "\"nodes\":[{\"name\":\"%s\",\"mesh\":0}],"
        "\"materials\":[{\"name\":\"%s_mat\",\"pbrMetallicRoughness\":"
        "{\"baseColorFactor\":[0.43,0.66,1.0,1.0],\"metallicFactor\":0.25,\"roughnessFactor\":0.4}}],"
        "\"meshes\":[{\"name\":\"%s\",\"primitives\":[{\"attributes\":{\"POSITION\":0,\"NORMAL\":1},\"indices\":2,\"material\":0}]}],"
        "\"buffers\":[{\"byteLength\":%u}],"
        "\"bufferViews\":["
        "{\"buffer\":0,\"byteOffset\":0,\"byteLength\":%u,\"target\":34962},"
        "{\"buffer\":0,\"byteOffset\":%u,\"byteLength\":%u,\"target\":34962},"
        "{\"buffer\":0,\"byteOffset\":%u,\"byteLength\":%u,\"target\":34963}],"
        "\"accessors\":["
        "{\"bufferView\":0,\"componentType\":5126,\"count\":%zu,\"type\":\"VEC3\",\"min\":[%.6f,%.6f,%.6f],\"max\":[%.6f,%.6f,%.6f]},"
        "{\"bufferView\":1,\"componentType\":5126,\"count\":%zu,\"type\":\"VEC3\"},"
        "{\"bufferView\":2,\"componentType\":5125,\"count\":%zu,\"type\":\"SCALAR\"}]}",
        name, name, name, bin_len,
        pos_len, pos_len, norm_len, pos_len + norm_len, idx_len,
        m->v_count, min_p[0], min_p[1], min_p[2], max_p[0], max_p[1], max_p[2],
        m->v_count, m->i_count
    );
    if (json_len <= 0 || (size_t)json_len >= sizeof(json)) return 1;
    json_pad = (4 - (json_len % 4)) % 4;
    total_len = 12u + 8u + (uint32_t)(json_len + json_pad) + 8u + bin_len;

    fp = fopen(path, "wb");
    if (!fp) return 1;
    fwrite("glTF", 1, 4, fp);
    write_u32_le(fp, 2u);
    write_u32_le(fp, total_len);
    write_u32_le(fp, (uint32_t)(json_len + json_pad));
    fwrite("JSON", 1, 4, fp);
    fwrite(json, 1, (size_t)json_len, fp);
    while (json_pad-- > 0) fputc(' ', fp);
    write_u32_le(fp, bin_len);
    fwrite("BIN\0", 1, 4, fp);
    fwrite(m->pos, 1, pos_len, fp);
    fwrite(m->norm, 1, norm_len, fp);
    fwrite(m->idx, 1, idx_len, fp);
    while (bin_pad-- > 0) fputc(0, fp);
    fclose(fp);
    printf("wrote %s (%u bytes, %zu tris)\n", path, total_len, m->i_count / 3);
    return 0;
}

int main(int argc, char **argv) {
    const char *out_path = argc > 1 ? argv[1] : "assets/models/hero.glb";
    Mesh m;
    int rc;
    memset(&m, 0, sizeof(m));
    add_box(&m, 0.0f, 0.25f, 0.0f, 0.6f, 0.25f, 0.6f);
    add_box(&m, 0.0f, 0.72f, 0.0f, 0.28f, 0.22f, 0.28f);
    add_uv_sphere(&m, 0.0f, 1.25f, 0.0f, 0.3f, 12, 20);
    rc = write_glb(&m, out_path, "hero");
    free(m.pos);
    free(m.norm);
    free(m.idx);
    return rc;
}
