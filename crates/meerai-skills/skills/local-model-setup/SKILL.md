# Local Model Setup

Set up a local GGUF (`llama-cpp`) or MLX (`mlx`) model from a Hugging Face link or `owner/repo` ID.

## Workflow

1. **Probe the host and inspect the repo first:**
   - Call `local_model-probe_system` to inspect OS, CPU/Apple Silicon, RAM, GPU VRAM, free disk space, installed runtimes (`llama-server`, `mlx-serve`, `ollama`, `hf`), existing `models.ini` presets, and downloaded local models.
   - Call `local_model-inspect_hf` with the user's Hugging Face URL or `owner/repo` ID (and optional `revision`).

2. **Summarize what fits:**
   - Report detected hardware, available memory budget, free disk space, and which runtimes are installed or running.
   - List repo format (`gguf` or `mlx`), gated warning if any, detected max context length, GGUF quant variants with sizes and fit ratings (`comfortable`, `tight`, `too_large`), `mmproj` vision projectors if present, draft models if present, or total MLX size.
   - Recommend the best option for the user's hardware (do not silently assume choices when multiple options exist).

3. **Confirm preferences before downloading or editing config:**
   - Use `question-ask` for any choice the user has not already specified:
     - Backend (`llama-cpp` vs `mlx`, when both apply)
     - Model quant / size (put the hardware-recommended option first)
     - Multimodal projector (`mmproj`) file if the repo includes vision projectors
     - Context size (`ctx-size`, capped to the repo's `max_context_length`) and optional KV cache quantization (`q8_0` or `f16`)
     - MLX server flags (`ctx_size`, `max_tokens`, `temp`, `kv_quant`, `prefix_cache_mem`, `prefix_cache_disk`, `no_splash`) when targeting MLX
     - Whether to start or restart the local server after setup

4. **Download the exact files:**
   - Call `local_model-download_hf` with exact `include` patterns from `local_model-inspect_hf`:
     - For GGUF: the chosen variant's `include_patterns` (including all split parts) plus the chosen `mmproj` path (and draft file if selected).
     - For MLX: omit `include` so the full repo (weights, tokenizer, and `config.json`) downloads.
   - If the download is gated and fails for auth, explain that `HF_TOKEN` must be set and stop without retrying blindly.

5. **Configure `llama-cpp` models.ini (for GGUF):**
   - Call `local_model-configure_llama` with the exact downloaded `model`, `shard`, `mmproj`, and `model_draft` paths returned by `local_model-download_hf`, plus the confirmed `ctx_size`, `n_gpu_layers`, `flash_attn`, `cache_type_k`, and `cache_type_v`.

6. **Start or restart the server if requested:**
   - Call `local_model-manage_server` for `llama_cpp` or `mlx` (passing the downloaded MLX model path and confirmed MLX flags).
   - Report the final preset ID, downloaded paths, context size, and server status.
