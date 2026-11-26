=====================
RST feature sample
=====================

:Author: docview tests
:Version: 1.0

.. contents:: On this page
   :depth: 2

.. sectnum::

Inline markup
=============

*Emphasis*, **strong**, ``literal``, `title reference`, :sub:`sub` and :sup:`sup`,
H\ :sub:`2`\ O, :abbr:`HDL (hardware description language)`, :kbd:`Ctrl+C`,
:code:`let x = 1;` and :math:`E = mc^2`. Escaped: \*not emphasis\*.

Links: Python_, `the docs`_, `inline <https://example.com/inline>`_, anonymous__,
a standalone https://example.com/plain, an internal `Lists and blocks`_ link,
an inline _`target here` and a footnote [1]_, an auto footnote [#]_, a named
one [#note]_, a symbol [*]_ and a citation [CIT2026]_. Substitutions: |name|,
|copy| and |logo|.

.. _Python: https://www.python.org/
.. _the docs: Python_
__ https://example.com/anonymous

.. |name| replace:: *docview*
.. |copy| unicode:: U+00A9 2026
.. |logo| image:: ../img/board.svg
   :width: 60

Lists and blocks
================

- Bullet one
- Bullet two

  - Nested bullet

1. First
2. Second

   a) nested alpha
   b) nested beta

#. auto one
#. auto two

Term
   Definition of the term.
Term 2 : classifier
   Another definition.

:Field: Value
:Long field name: Value with
   a continuation line.

-a            Option a.
-b FILE       Option b with an argument.
--long=VALUE  A long option.

| Line block, first line
|    indented line
| last line

    A block quote.

    -- Someone Famous

>>> print("doctest")
doctest

Paragraph followed by a literal block::

    fn main() {
        println!("literal");
    }

Quoted literal block:

::

> quoted line one
> quoted line two

Tables
======

=====  =====  ======
  A      B    A or B
=====  =====  ======
False  False  False
True   False  True
=====  =====  ======

.. csv-table:: Signals
   :header: "Name", "Width", "Notes"
   :widths: 10, 5, 30

   clk, 1, "Main clock, 50 MHz"
   data, 8, Bus

.. list-table:: Ports
   :header-rows: 1

   * - Port
     - Direction
   * - ``clk``
     - in

Directives
==========

.. note:: A note admonition.

.. warning::

   A warning with **markup**.

.. admonition:: Custom title

   A generic admonition.

.. code-block:: verilog
   :caption: counter.v

   always @(posedge clk) q <= q + 1;

.. math::

   \int_0^1 x^2 \, dx = \frac{1}{3}

.. wavedrom::

   { signal: [ { name: 'clk', wave: 'p...' } ] }

.. figure:: ../img/board.svg
   :alt: Board
   :width: 200

   The figure caption.

   And a legend paragraph.

.. topic:: A topic

   Topic body.

.. sidebar:: Sidebar

   Sidebar body.

.. rubric:: A rubric

.. include:: part.rst

.. include:: part.rst
   :literal:

.. raw:: html

   <p class="raw-kept">Raw HTML <script>alert(1)</script>kept but sanitized.</p>

.. versionadded:: 1.2
   Added something.

.. py:function:: connect(host, port=80)

   Connect to a server.

.. role:: red
   :class: text-red

Custom role: :red:`red text`.

.. bogus-directive:: arg

   Unknown directives show a badge.

Footnotes
=========

.. [1] Manual footnote.
.. [#] Auto-numbered footnote.
.. [#note] Named auto footnote.
.. [*] Symbol footnote.
.. [CIT2026] A citation.

.. Comments are not shown.
