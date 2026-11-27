# Other Markdown dialects

[TOC]

## Obsidian

> [!faq]- A foldable question
> The answer, hidden until opened.

> [!example] Custom title
> Obsidian callout types map onto the five alert colours.

> [!bug]+
> Expanded by default.

Highlights: ==marked text==. Wiki links: [[gfm]] and [[gfm#Tables and lists|the tables section]].
An embedded image with a width: ![[img/board.svg|120]]

## Heading attributes {#custom-id .custom-class}

Link to [the heading above](#custom-id).

## MkDocs Material

!!! note "MkDocs note"
    Admonition body with **Markdown**.

??? tip "Collapsed tip"
    Hidden until opened.

=== "Python"

    ```python
    print("hello")
    ```

=== "Rust"

    ```rust
    fn main() { println!("hello"); }
    ```

## Docusaurus and VuePress

:::tip[Docusaurus title]
A Docusaurus admonition.
:::

:::danger
Danger, no title.
:::

::: warning VuePress style
Space after the colons.
:::

:::details Show more
Details container.
:::

## Insertions and abbreviations

Text with ++inserted words++. The HTML and CSS specs are abbreviations.

*[HTML]: HyperText Markup Language
*[CSS]: Cascading Style Sheets

## GitLab

[[_TOC_]]
