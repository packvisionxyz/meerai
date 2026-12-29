# Studio Frontend and Web UI Engineering

Build accessible, responsive, resilient web and app interfaces across React, Vue, Svelte, Solid, Leptos, HTMX, or Flutter web. Use `studio-game-ui` for game HUDs and Canvas UI, and `studio-backend-api` for server endpoints, schemas, and persistence.

## 1. Component Boundaries and Design Tokens

- Keep UI components small and single-purpose: separate data-fetching/state containers from pure presentational components.
- Consume W3C DTCG `2025.10` semantic tokens (CSS variables, Tailwind `@theme`, or generated token constants) instead of hardcoding brand hex values or spacing magic numbers.
- Share request and response types with the backend through `assets/contracts/` (OpenAPI/JSON Schema) or `packages/shared/` rather than duplicating field names manually.

## 2. Complete UI States and Forms

- Design and wire every data-driven view for all four core states: **loading** (skeleton or stable placeholder preventing layout shift), **empty** (clear next action), **error** (actionable retry without raw stack traces), and **ready**.
- Handle **offline** / slow-network states and roll back **optimistic updates** visibly when the server rejects a mutation.
- Validate forms both client-side (instant field-level messages) and server-side (mapping API field errors back onto inputs). Disable duplicate submissions while in flight.

## 3. Accessibility, Security, and Performance

- Use semantic HTML landmarks, native `<button>`/`<a>` elements, visible keyboard focus rings, logical tab order, and proper ARIA labels.
- Maintain WCAG AA contrast (`>= 4.5:1` body, `>= 3:1` large text/UI), `>= 44x44 pt` (`48x48 dp`) touch targets with `>= 12 px` spacing, and `tabular-nums` on dynamic counters.
- Render untrusted strings with text escaping (`textContent`), never raw HTML injection. Keep Content Security Policy strict.
- Track Core Web Vitals (`LCP`, `INP`, `CLS`), route-level code splitting, image dimensions (`width`/`height`), and zero horizontal overflow on mobile.

Load [architecture-and-checks.md](architecture-and-checks.md) for state-ownership splits, responsive/XSS guards, and E2E verification checklists.

## Verification

1. Run the project's typecheck, lint, unit tests, and production build (for example `just check && just test && just build`).
2. Build the app and run `studio_browser_probe(static_dir: "dist")` (or pass `url` if a loopback server is already running) on desktop (`1280x720`) and mobile (`390x844`, `mobile: true`), checking zero console errors, zero failed HTTP requests, and zero horizontal overflow.
3. Verify loading, empty, error, and happy-path states plus keyboard navigation and contrast. Report measured results and any untested browsers or screen readers.

## References

- [architecture-and-checks.md](architecture-and-checks.md) — state ownership, responsive layout rules, XSS/DOM hygiene, Core Web Vitals budgets, and E2E flow checklist.
