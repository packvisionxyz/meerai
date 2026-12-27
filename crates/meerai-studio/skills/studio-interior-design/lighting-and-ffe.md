# Lighting & FF&E Specification

## Room Ergonomics (Metric)

- Primary walkway: 900–1200 mm; secondary lane: 600–900 mm.
- Sofa to coffee table: 400–450 mm.
- TV viewing distance: 1.5x to 2.5x screen diagonal.
- Dining width per diner: 600–750 mm; chair pull-out behind table: 900 mm (1200 mm walk-behind).

## Layered Lighting (CCT & CRI)

Combine three layers: ambient (overall fill), task (counters, desks, reading), and accent (artwork, millwork, texture).

- 2200K–2400K (ultra-warm): bedside, evening mood, accent sconces.
- 2700K (warm white): living rooms, bedrooms, dining areas.
- 3000K (warm-neutral): kitchens, bathrooms, laundry, work zones.
- 4000K+ (cool white): reserve for garages, workshops, and utility rooms.
- CRI 90–94 minimum for residential interiors; CRI 95+ with high R9 for artwork, natural wood grain, and food prep.

## FF&E Schedule Fields (`.boq.json`)

Map each item consistently: `code` (for example `FF-01`, `LIG-01`, `EQU-01`), `division` (`Furniture`, `Lighting`, `Finishes`, `Equipment`), `description` (brand, dimensions W x D x H mm, finish/RAL code, lead time), `unit` (`ea`, `set`, `m2`), `quantity`, and `unitRate`.
