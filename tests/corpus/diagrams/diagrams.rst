=========================
Diagram sample (RST)
=========================

Every bundled diagram kind, plus one that needs an external tool.

wavedrom
--------

.. wavedrom::

   { signal: [ { name: 'clk', wave: 'p.....' }, { name: 'req', wave: '01..0.' }, { name: 'ack', wave: '0.1..0' } ] }

mermaid
-------

.. mermaid::

   flowchart LR
     A[Source] --> B{Parse}
     B -->|ok| C[HTML]
     B -->|error| D[Problems]

mermaid-seq
-----------

.. mermaid::

   sequenceDiagram
     CPU->>VDP: write register 17
     VDP-->>CPU: ack

graphviz
--------

.. graphviz::

   digraph pipeline {
     rankdir=LR;
     node [shape=box];
     CPU -> VDP -> HDMI;
   }

svgbob
------

.. svgbob::

   .---.      .------.
   | A |----->|  B   |
   '---'      '------'

ditaa
-----

.. ditaa::

   +--------+   +-------+
   |  CPU   |-->|  VDP  |
   +--------+   +-------+

pikchr
------

.. pikchr::

   arrow right 150% "Source"
   box rad 10px "Parser" fit
   arrow right 150% "HTML"

vegalite
--------

.. vegalite::

   {
     "data": { "values": [ { "a": "fetch", "b": 3 }, { "a": "decode", "b": 1 }, { "a": "execute", "b": 4 } ] },
     "mark": "bar",
     "encoding": { "x": { "field": "a", "type": "nominal" }, "y": { "field": "b", "type": "quantitative" } }
   }

vegalite-file
-------------

.. vegalite::

   {
     "data": { "url": "data/latency.csv" },
     "mark": "bar",
     "encoding": { "x": { "field": "stage", "type": "nominal" }, "y": { "field": "ns", "type": "quantitative" } }
   }

vega
----

.. vega::

   {
     "width": 200, "height": 100,
     "data": [ { "name": "t", "values": [ { "x": 1, "y": 28 }, { "x": 2, "y": 55 }, { "x": 3, "y": 43 } ] } ],
     "scales": [
       { "name": "x", "type": "band", "domain": { "data": "t", "field": "x" }, "range": "width" },
       { "name": "y", "domain": { "data": "t", "field": "y" }, "range": "height" }
     ],
     "marks": [ { "type": "rect", "from": { "data": "t" }, "encode": { "enter": {
       "x": { "scale": "x", "field": "x" }, "width": { "scale": "x", "band": 1 },
       "y": { "scale": "y", "field": "y" }, "y2": { "scale": "y", "value": 0 } } } } ]
   }

bytefield
---------

.. bytefield::

   (draw-column-headers)
   (draw-box "Address" {:span 4})
   (draw-box "Size" {:span 2})
   (draw-box "Flags" {:span 2})
   (draw-gap "Payload")
   (draw-bottom)

nomnoml
-------

.. nomnoml::

   [Document|path;format|render()] -> [Renderer]
   [Renderer] <:- [AsciiDoc]
   [Renderer] <:- [Markdown]

plantuml
--------

.. plantuml::

   @startuml
   Alice -> Bob: hello
   @enduml
