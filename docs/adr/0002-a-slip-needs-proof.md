# A slip needs proof

Nibla marks a step wrong only when it has numbers for which the two lines disagree. If the engine can't decide, Nibla stays quiet. One false alarm costs more trust than one missed slip.

In a test on 2026-12-27, Compute Engine 0.238.0 confirmed most correct steps but returned `undefined`, not `false`, for wrong ones. Trying random numbers in both lines caught all three wrong steps tested. The checker therefore needs both methods.
