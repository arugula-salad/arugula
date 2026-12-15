---
section: Fixed
title: A character on a Linux call starts speaking sooner
line: "On a Linux machine, a character on a call starts each line sooner: Kokoro no longer spreads a short clause over every CPU."
headline: no
---
Off Apple silicon, Kokoro ran each clause on every CPU, and a short
clause spends more time sharing out the work than doing it. It now uses
at most 4 threads, or fewer when the machine (or its container) has
fewer CPUs. In an 8-CPU Linux VM, the first words of a reply came about
20% sooner; on machines with many more CPUs the gain should be larger.
