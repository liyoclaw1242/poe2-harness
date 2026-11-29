"""Campaign drop tables: the uncut skill gem level and support gem tier that can drop by a character level.

A leaf module: the leveling stages (scan.STAGES), the switch checklist and the check-up all read these, so a stage's
tier caps and the check-up's gem cap come from one table.
"""
from __future__ import annotations

import math

# poe2wiki: uncut skill gem level that can drop at an area level (L1 from the start)
GEM_DROP = [(1, 1), (2, 4), (5, 15), (10, 37), (14, 58), (20, 80)]
# poe2wiki / poe-vault: support gem tier by area level
SUPPORT_DROP = [(1, 1), (2, 16), (3, 33), (4, 45), (5, 55)]


def level_for_tier(tier: int, table=GEM_DROP) -> int:
    """Character level at which an uncut gem of this level can drop (linear between table points)."""
    if tier <= table[0][0]:
        return table[0][1]
    for (t0, l0), (t1, l1) in zip(table, table[1:]):
        if tier <= t1:
            return math.ceil(l0 + (tier - t0) * (l1 - l0) / (t1 - t0))
    return table[-1][1]


def max_level_for(level: int, table) -> int:
    """Highest uncut gem level / support tier that can have dropped by this character level."""
    best = 1
    for t in range(1, table[-1][0] + 1):   # the table's last row is the highest tier/level there is
        if level_for_tier(t, table) <= level:
            best = t
    return best
