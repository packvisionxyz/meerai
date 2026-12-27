import 'package:material_ui/material_ui.dart';

import '../../../ui/widgets/starter_prompts.dart';

List<StarterPrompt> studioStarterPromptsForKind(String studioKind) {
  return switch (studioKind) {
    'game' => const [
      StarterPrompt(
        icon: Icons.architecture_outlined,
        title: 'Design game architecture & constitution',
        prompt:
            'Design the game architecture and update CONSTITUTION.md',
      ),
      StarterPrompt(
        icon: Icons.sports_esports_outlined,
        title: 'Scaffold a playable Three.js prototype plan',
        prompt:
            'Scaffold a playable Three.js WebGPU prototype plan and list needed assets',
      ),
      StarterPrompt(
        icon: Icons.palette_outlined,
        title: 'Plan hero sprite sheet & animations',
        prompt:
            'Plan the hero character sprite sheet, animations, and state machine',
      ),
      StarterPrompt(
        icon: Icons.checklist_outlined,
        title: 'Design 60 Hz physics colliders & controls',
        prompt:
            'Design deterministic 60 Hz Rapier physics colliders and player controls',
      ),
    ],
    'video' => const [
      StarterPrompt(
        icon: Icons.movie_outlined,
        title: 'Write a 60-second shot list & storyboard',
        prompt:
            'Write a 60-second shot list and storyboard outline for this project',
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
        prompt:
            'Design a stem layout and -14 LUFS mastering chain for this project',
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
        prompt:
            'Design the frontend, backend, database schema, and shared API contracts',
      ),
      StarterPrompt(
        icon: Icons.checklist_outlined,
        title: 'Break down fullstack milestones across workers',
        prompt:
            'Break down fullstack milestones across API, frontend, backend, and QA workers',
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
        prompt:
            'Add optional AI prompt templates, golden eval suites, and MCP tools',
      ),
    ],
    _ => const [
      StarterPrompt(
        icon: Icons.architecture_outlined,
        title: 'Review project & update constitution',
        prompt:
            'Review this project and update CONSTITUTION.md with goals',
      ),
      StarterPrompt(
        icon: Icons.checklist_outlined,
        title: 'Break down next milestone across workers',
        prompt: 'Break down the next milestone across specialist workers',
      ),
      StarterPrompt(
        icon: Icons.palette_outlined,
        title: 'Design prompt templates & golden evals',
        prompt:
            'Design prompt templates and golden eval checks for this app',
      ),
    ],
  };
}
