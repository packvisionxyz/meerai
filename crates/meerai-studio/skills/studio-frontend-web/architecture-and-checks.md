# Frontend State Ownership, Security, and Verification Checklist

Stack-agnostic architecture rules and browser verification checks for web and app UIs.

## 1. State Ownership Split

| State Kind | Where It Lives | Anti-Pattern to Avoid |
| --- | --- | --- |
| Server data (fetched records) | Query/cache layer with explicit invalidation | Copying API responses into ad-hoc global mutable stores |
| Shareable view state (filters, tabs, page, sort) | URL query/hash params | Losing user view on refresh or shared links |
| Transient UI state (drawer open, hover, draft text) | Local component state | Lifting temporary toggles to root app context |
| Cross-feature session state (auth, theme, locale) | Dedicated typed provider/store | Prop-drilling through 5+ unrelated layers |

## 2. Responsive Layout and Overflow Rules

- Build mobile-first (`390x844`) and expand cleanly across tablet (`768x1024`) and desktop (`1280x720` / `1440x900`).
- Test worst-case strings (long usernames, `999,999` counters, translated labels) with `overflow-wrap`, truncation/ellipsis, or flexible flex/grid sizing (`min-w-0`).
- Respect safe-area insets (`env(safe-area-inset-*)`) and reserve explicit `aspect-ratio` or dimensions on media so images never shift layout on load (`CLS <= 0.1`).

## 3. DOM Safety and Auth Hygiene

- Never interpolate untrusted input into raw HTML sinks (`innerHTML`, `dangerouslySetInnerHTML`, `v-html`, unescaped templates).
- Store session tokens in `HttpOnly`, `Secure`, `SameSite` cookies when possible; never embed admin secrets or private API keys in frontend bundles.
- Treat client-side route guards and hidden buttons as UX only—authorization always runs on the server.

## 4. Performance Targets

| Metric | Target | Primary Lever |
| --- | --- | --- |
| `LCP` (Largest Contentful Paint) | `<= 2.5 s` | Inline critical CSS, preload hero media, split non-critical routes |
| `INP` (Interaction to Next Paint) | `<= 200 ms` | Avoid long main-thread tasks, debounce heavy filters, virtualize long lists |
| `CLS` (Cumulative Layout Shift) | `<= 0.1` | Reserve media/skeleton bounds, avoid inserting banners above content |

## 5. E2E Flow Verification Checklist

1. Cold load renders shell with zero console errors, zero uncaught rejections, and zero `404`/`500` requests.
2. Primary user flow completes end-to-end (create -> read -> update -> delete or domain equivalent) with persisted state surviving page reload.
3. Invalid form inputs show inline errors without clearing valid fields; simulated `500`/offline errors show retry UI.
4. Keyboard-only pass reaches every primary action in logical order and closes dialogs cleanly on `Escape`.
5. Desktop (`1280x720`) and mobile (`390x844`) captures in `studio/renders/` show readable contrast and zero clipped controls.
