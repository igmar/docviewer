=========================
Sphinx extensions sample
=========================

Code: line numbers and emphasis
===============================

.. code-block:: python
   :caption: Squares
   :name: code-squares
   :linenos:
   :lineno-start: 10
   :emphasize-lines: 2,3

   def squares(n):
       for i in range(n):  # emphasised
           yield i * i     # emphasised
   print(list(squares(4)))

.. literalinclude:: conf.py
   :language: python
   :lines: 2-3
   :emphasize-lines: 1

Numbered figures, tables and equations
======================================

.. _fig-board:

.. figure:: board.svg
   :width: 160

   The board.

.. table:: Signals
   :name: tbl-signals

   ======  =====
   Name    Width
   ======  =====
   clk     1
   data    8
   ======  =====

.. math::
   :label: euler

   e^{i\pi} + 1 = 0

.. math::
   :label: sum

   \sum_{k=1}^{n} k = \frac{n(n+1)}{2}

See :numref:`fig-board`, :numref:`tbl-signals`, :numref:`Listing {number} ("{name}") <code-squares>`,
and equations :eq:`euler` and :eq:`sum`.

sphinx-design
=============

:bdg-primary:`primary` :bdg-success-line:`success` :bdg-link-info:`docs <https://example.com>`
:octicon:`rocket;1.2em` :octicon:`mark-github` :fab:`github` :fas:`bolt`

.. grid:: 1 2 3 3
   :gutter: 2

   .. grid-item-card:: :octicon:`book` Guide
      :link: https://example.com

      A card with a link over the whole card.

   .. grid-item-card:: Header and footer

      Header text
      ^^^
      Card body.
      +++
      Footer text

   .. grid-item-card:: Third

      Plain card.

.. dropdown:: A dropdown
   :color: info
   :icon: info

   Hidden until opened.

.. tab-set::

   .. tab-item:: Linux

      Install with ``apt``.

   .. tab-item:: macOS

      Install with ``brew``.

.. tab-set-code::

   .. code-block:: python

      print("hi")

   .. code-block:: rust

      fn main() { println!("hi"); }

.. button-link:: https://example.com
   :color: success

   A button

sphinx-tabs
===========

.. tabs::

   .. tab:: Apples

      Apples are green, or red.

   .. code-tab:: c

      int main(void) { return 0; }

Columns and videos
==================

.. hlist::
   :columns: 3

   * alpha
   * beta
   * gamma
   * delta
   * epsilon

.. youtube:: dQw4w9WgXcQ

.. video:: media/clip.webm
   :width: 320

Citations
=========

The TeX book :cite:p:`knuth1984`, logical clocks :cite:p:`lamport1978`; as told by :cite:t:`goedel2003`.

.. bibliography::
