import 'package:material_ui/material_ui.dart';

import '../../../ui/widgets/starter_prompts.dart';

List<StarterPrompt> studioStarterPromptsForKind(
  String studioKind, {
  String? targetRuntime,
}) {
  return switch (studioKind) {
    'game' => [
      const StarterPrompt(
        icon: Icons.architecture_outlined,
        title: 'Design game architecture & constitution',
        prompt: 'Design the game architecture and update CONSTITUTION.md',
      ),
      switch (targetRuntime) {
        'rust_gpu' => const StarterPrompt(
          icon: Icons.sports_esports_outlined,
          title: 'Scaffold a playable Rust wgpu prototype plan',
          prompt: 'Check required Rust/WASM toolchains, scaffold a playable wgpu 24 + WASM WebGL2 prototype plan, and list needed assets',
        ),
        'c_webgl' => const StarterPrompt(
          icon: Icons.sports_esports_outlined,
          title: 'Scaffold a playable C99 WebGL2 prototype plan',
          prompt: 'Check required C99/Emscripten toolchains, scaffold a playable C99 + GLSL ES 3.00 WebGL2 prototype plan, and list needed assets',
        ),
        _ => const StarterPrompt(
          icon: Icons.sports_esports_outlined,
          title: 'Scaffold a playable Three.js prototype plan',
          prompt: 'Scaffold a playable Three.js WebGPU prototype plan and list needed assets',
        ),
      },
      const StarterPrompt(
        icon: Icons.palette_outlined,
        title: 'Plan hero sprite sheet & animations',
        prompt: 'Plan the hero character sprite sheet, animations, and state machine',
      ),
      const StarterPrompt(
        icon: Icons.checklist_outlined,
        title: 'Design 60 Hz physics colliders & controls',
        prompt: 'Design deterministic 60 Hz Rapier physics colliders and player controls',
      ),
    ],
    'video' => const [
      StarterPrompt(
        icon: Icons.movie_outlined,
        title: 'Write a 60-second shot list & storyboard',
        prompt: 'Write a 60-second shot list and storyboard outline for this project',
      ),
      StarterPrompt(
        icon: Icons.graphic_eq_outlined,
        title: 'Plan voiceover, SFX cues & captions',
        prompt: 'Plan voiceover script, SFX cues, and caption timing',
      ),
      StarterPrompt(
        icon: Icons.architecture_outlined,
        title: 'Design a multi-track OTIO timeline',
        prompt: 'Design a multi-track OTIO timeline structure with safe areas',
      ),
    ],
    'audio' => const [
      StarterPrompt(
        icon: Icons.graphic_eq_outlined,
        title: 'Design stem layout & -14 LUFS master chain',
        prompt: 'Design a stem layout and -14 LUFS mastering chain for this project',
      ),
      StarterPrompt(
        icon: Icons.checklist_outlined,
        title: 'Create a Foley & SFX cue sheet',
        prompt: 'Create a Foley and SFX cue sheet organized by scene',
      ),
      StarterPrompt(
        icon: Icons.movie_outlined,
        title: 'Outline podcast structure & cut markers',
        prompt:
            'Outline a podcast episode structure with transcript cut markers',
      ),
    ],
    'design' => const [
      StarterPrompt(
        icon: Icons.palette_outlined,
        title: 'Define W3C DTCG OKLCH semantic tokens',
        prompt:
            'Define W3C DTCG 2025.10 OKLCH semantic color and spacing tokens',
      ),
      StarterPrompt(
        icon: Icons.architecture_outlined,
        title: 'Plan responsive artboards & WCAG checks',
        prompt: 'Plan responsive artboards and WCAG AA contrast checks',
      ),
      StarterPrompt(
        icon: Icons.checklist_outlined,
        title: 'Outline reusable Flutter & React components',
        prompt: 'Outline reusable components for Flutter and React export',
      ),
    ],
    'dev' => const [
      StarterPrompt(
        icon: Icons.architecture_outlined,
        title: 'Design frontend, backend & API contracts',
        prompt: 'Design the frontend, backend, database schema, and shared API contracts',
      ),
      StarterPrompt(
        icon: Icons.checklist_outlined,
        title: 'Break down fullstack initiatives across workers',
        prompt: 'Break down fullstack initiatives across API, frontend, backend, and QA workers',
      ),
      StarterPrompt(
        icon: Icons.palette_outlined,
        title: 'Wire UI tokens, auth & automated QA tests',
        prompt:
            'Wire design tokens, auth/validation rules, and automated tests',
      ),
      StarterPrompt(
        icon: Icons.extension_outlined,
        title: 'Add optional AI prompts, evals & MCP tools',
        prompt: 'Add optional AI prompt templates, golden eval suites, and MCP tools',
      ),
    ],
    'architecture' => const [
      StarterPrompt(
        icon: Icons.architecture_outlined,
        title: 'Declare units, datum & IFC4 spatial hierarchy',
        prompt: 'Update CONSTITUTION.md with units and datum, and plan the IFC4 spatial hierarchy',
      ),
      StarterPrompt(
        icon: Icons.checklist_outlined,
        title: 'Generate floor plan DXF & massing IFC',
        prompt: 'Generate a parametric floor plan (.dxf) and massing model (.ifc) with layer checks',
      ),
      StarterPrompt(
        icon: Icons.receipt_long_outlined,
        title: 'Draft a CSI-division BOQ schedule',
        prompt: 'Draft a Bill of Quantities (.boq.json) with contingency and flag items needing architect review',
      ),
    ],
    'civil' => const [
      StarterPrompt(
        icon: Icons.public_outlined,
        title: 'Define site CRS, parcel & GeoJSON alignments',
        prompt: 'Document the site CRS/datum in CONSTITUTION.md and generate a GeoJSON parcel and road alignment',
      ),
      StarterPrompt(
        icon: Icons.calculate_outlined,
        title: 'Create preliminary structural calc sheets',
        prompt: 'Create preliminary .calc.json checks with utilization ratios and licensed PE review flags',
      ),
      StarterPrompt(
        icon: Icons.receipt_long_outlined,
        title: 'Estimate earthwork & concrete BOQ',
        prompt: 'Build a civil Bill of Quantities (.boq.json) for earthwork, concrete, and utilities',
      ),
    ],
    'eda' => const [
      StarterPrompt(
        icon: Icons.memory_outlined,
        title: 'Plan schematic blocks, rails & net classes',
        prompt: 'Design the schematic architecture, power rails, decoupling plan, and differential pair naming',
      ),
      StarterPrompt(
        icon: Icons.checklist_outlined,
        title: 'Generate KiCad PCB & DFM check',
        prompt: 'Generate a sample KiCad schematic, 2-layer PCB, Gerber, and BOM then run EDA inspection',
      ),
      StarterPrompt(
        icon: Icons.calculate_outlined,
        title: 'Verify SPICE simulation & BOM cost rollup',
        prompt: 'Inspect the SPICE netlist and evaluate BOM populated/DNP counts and batch cost',
      ),
    ],
    'hdl' => const [
      StarterPrompt(
        icon: Icons.developer_board_outlined,
        title: 'Design synthesizable SystemVerilog RTL spec',
        prompt: 'Draft a clean SystemVerilog RTL block spec with clock/reset strategy and CDC boundaries',
      ),
      StarterPrompt(
        icon: Icons.timeline_outlined,
        title: 'Build testbench, SDC & VCD waveform check',
        prompt: 'Generate RTL, SDC constraints, and a VCD waveform, then inspect lint and timing diagram',
      ),
      StarterPrompt(
        icon: Icons.layers_outlined,
        title: 'Plan floorplan DEF & tapeout signoff checklist',
        prompt: 'Inspect LEF/DEF die area and create a preliminary timing/power signoff checklist',
      ),
    ],
    _ => const [
      StarterPrompt(
        icon: Icons.architecture_outlined,
        title: 'Review project & update constitution',
        prompt: 'Review this project and update CONSTITUTION.md with goals',
      ),
      StarterPrompt(
        icon: Icons.checklist_outlined,
        title: 'Break down next initiative across workers',
        prompt: 'Break down the next initiative across specialist workers',
      ),
      StarterPrompt(
        icon: Icons.palette_outlined,
        title: 'Design prompt templates & golden evals',
        prompt: 'Design prompt templates and golden eval checks for this app',
      ),
    ],
  };
}
