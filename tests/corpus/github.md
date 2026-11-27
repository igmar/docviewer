---
title: GitHub parity sample
tags:
  - markdown
  - github
draft: false
---

<a name="top"></a>
<h1 align="center">GitHub parity</h1>

<p align="center">
  <picture>
    <source media="(prefers-color-scheme: dark)" srcset="img/logo-dark.svg">
    <img alt="Project logo" src="img/logo-light.svg">
  </picture>
</p>

<p align="center">Centred text, the way READMEs start.</p>

## Emoji

Shortcodes use Unicode: :rocket: :+1: :tada: :warning: :white_check_mark:.
GitHub-only image emoji keep their name: :shipit:.

## Math

Inline math with dollars $E = mc^2$ and with backticks $`\sqrt{x^2+y^2}`$.

$$
\int_0^1 x^2\,dx = \frac{1}{3}
$$

```math
\begin{aligned}
a &= b + c \\
d &= e \cdot f
\end{aligned}
```

## Alerts

> [!NOTE]
> Useful information.

> [!TIP]
> Helpful advice.

> [!IMPORTANT]
> Key information.

> [!WARNING]
> Urgent info.

> [!CAUTION]
> Negative outcomes.

## Light and dark images

![Light only](img/logo-light.svg#gh-light-mode-only)
![Dark only](img/logo-dark.svg#gh-dark-mode-only)

## Maps

```geojson
{
  "type": "FeatureCollection",
  "features": [
    { "type": "Feature", "properties": { "name": "Utrecht", "marker-color": "#d1495b" },
      "geometry": { "type": "Point", "coordinates": [5.1214, 52.0907] } },
    { "type": "Feature", "properties": { "name": "Amsterdam" },
      "geometry": { "type": "Point", "coordinates": [4.9041, 52.3676] } },
    { "type": "Feature", "properties": { "name": "Route", "stroke": "#1f8a4c", "stroke-width": 3 },
      "geometry": { "type": "LineString", "coordinates": [[5.1214, 52.0907], [5.0, 52.25], [4.9041, 52.3676]] } },
    { "type": "Feature", "properties": { "name": "Area", "fill": "#8250df" },
      "geometry": { "type": "Polygon", "coordinates": [[[4.7, 52.0], [5.3, 52.0], [5.3, 52.45], [4.7, 52.45], [4.7, 52.0]]] } }
  ]
}
```

```topojson
{
  "type": "Topology",
  "objects": {
    "shapes": {
      "type": "GeometryCollection",
      "geometries": [
        { "type": "Polygon", "arcs": [[0, 1]], "properties": { "name": "West" } },
        { "type": "Polygon", "arcs": [[2, 0]], "properties": { "name": "East" } }
      ]
    }
  },
  "arcs": [
    [[10, 50], [10, 40]],
    [[10, 40], [0, 40], [0, 50], [10, 50]],
    [[10, 40], [20, 40], [20, 50], [10, 50]]
  ]
}
```

## 3D models

```stl
solid tetra
  facet normal 0 0 -1
    outer loop
      vertex 0 0 0
      vertex 1 0 0
      vertex 0 1 0
    endloop
  endfacet
  facet normal 0 -1 0
    outer loop
      vertex 0 0 0
      vertex 0 0 1
      vertex 1 0 0
    endloop
  endfacet
  facet normal -1 0 0
    outer loop
      vertex 0 0 0
      vertex 0 1 0
      vertex 0 0 1
    endloop
  endfacet
  facet normal 1 1 1
    outer loop
      vertex 1 0 0
      vertex 0 0 1
      vertex 0 1 0
    endloop
  endfacet
endsolid tetra
```

A binary STL file referenced as an image:

![Stepped pyramid](models/pyramid.stl)

## Collapsed sections

<details>
<summary>Click to expand</summary>

Hidden **Markdown** content.

</details>

<details open>
<summary>Open by default</summary>

Visible content.

</details>

[Back to top](#top)
