import math
import multiprocessing
from collections import Counter, defaultdict

from obstacles import CORNER_M, Obstacles, Spots
from posts import Post
from rows import Member, assign, choose_sides, find_medians, position_of, row_summary
from shapely.geometry import Point
from street_index import StreetIndex, beside, heading_to, signed_offset
from wires import build_wires

FROM_KERB_M = 0.30
OTHER_OFFSETS_M = (0.30, 0.20, 0.45)
SHIFTS_M = (0.0, *(sign * step for step in range(1, 13) for sign in (1.0, -1.0)))
SAME_ROW_M = 8.0
SAME_POST_M = 3.0
CLEARLY_BOTH_M = 5.0
SAME_SPOT_M = 2.5
LOOSE_REACH_M = 25.0
NUDGES_M = (1.5, 3.0, 4.5)
FAR_MOVE_M = 5.0
WORKERS = 6
BATCHES = 48
SHARED: dict = {}


def settle(member: Member, obstacles: Obstacles, result: Counter) -> tuple | None:
    sides = (member.side,) if member.median_offset is not None else (member.side, -member.side)
    for side in sides:
        member.side = side
        for corner_m in (CORNER_M, 1.0):
            for shift in SHIFTS_M:
                for outward in OTHER_OFFSETS_M:
                    point = position_of(member, shift, outward)
                    if obstacles.reason(point, member.chain, corner_m) is None:
                        result["moved_to_other_side"] += side != sides[0]
                        return point
    return None


def absorb(kept: Post, other: Post) -> None:
    kept.luminaires |= other.luminaires
    kept.poles |= other.poles
    kept.heads = max(kept.heads, other.heads)


def spaced(row: list, result: Counter) -> list:
    kept = []
    for member in sorted(row, key=lambda member: member.chain.line.project(Point(member.post.final))):
        if kept:
            last = kept[-1].post
            gap = math.dist(last.final, member.post.final)
            distinct = (member.post.identity, member.post.circuit) != (last.identity, last.circuit)
            if gap < SAME_POST_M or gap < SAME_ROW_M and not (
                    distinct and math.dist(last.point, member.post.point) >= CLEARLY_BOTH_M):
                absorb(last, member.post)
                result["merged_in_row"] += 1
                continue
        kept.append(member)
    return kept


def unique(members: list, result: Counter) -> list:
    cells = defaultdict(list)
    kept = []
    for member in members:
        point = member.post.final
        column, line = math.floor(point[0] / SAME_SPOT_M), math.floor(point[1] / SAME_SPOT_M)
        near = (other for dx in (-1, 0, 1) for dy in (-1, 0, 1) for other in cells.get((column + dx, line + dy), ()))
        same = next((other for other in near if math.dist(other.post.final, point) < SAME_SPOT_M), None)
        if same is None:
            cells[column, line].append(member)
            kept.append(member)
        else:
            absorb(same.post, member.post)
            result["merged_across_streets"] += 1
    return kept


def place_loose(post: Post, index: StreetIndex, obstacles: Obstacles) -> bool:
    nearby = sorted(index.near(post.point, LOOSE_REACH_M), key=lambda item: item[1] - item[0].half)
    point = post.point
    if nearby:
        street, distance = nearby[0]
        along, offset = signed_offset(street.line, post.point)
        if distance < street.half + FROM_KERB_M:
            side = math.copysign(1.0, offset)
            point = beside(street.line, along, side * (street.half + FROM_KERB_M))
        spot = street.line.interpolate(street.line.project(Point(point)))
        post.heading = heading_to(point, (spot.x, spot.y))
    free = next((spot for spot in nudges(point)
                 if not index.in_carriageway(spot) and not obstacles.buildings.contains(spot)), None)
    post.final = free
    return free is not None


def nudges(point: tuple):
    yield point
    for reach in NUDGES_M:
        for turn in range(8):
            angle = turn * math.pi / 4
            yield point[0] + reach * math.cos(angle), point[1] + reach * math.sin(angle)


def place_chains(chains: list, index: StreetIndex, obstacles: Obstacles) -> tuple[list, list, Counter]:
    placed, result = [], Counter()
    for chain, members in chains:
        find_medians(members, index)
        choose_sides(members)
        rows = defaultdict(list)
        for member in members:
            point = settle(member, obstacles, result)
            if point is None:
                result["dropped_no_free_spot"] += 1
                continue
            member.post.final = point
            result["moved_over_5m"] += math.dist(point, member.post.point) > FAR_MOVE_M
            near = chain.line.interpolate(chain.line.project(Point(point)))
            member.post.heading = heading_to(point, (near.x, near.y))
            rows[member.side].append(member)
        for row in rows.values():
            placed += spaced(row, result)
    result.update({f"streets_{key}": value for key, value in row_summary(dict(chains)).items()})
    return placed, build_wires(placed, index, obstacles.buildings), result


def place_batch(number: int) -> tuple:
    batches, index, obstacles = SHARED["job"]
    return place_chains(batches[number], index, obstacles)


def in_parallel(chains: dict, index: StreetIndex, obstacles: Obstacles, part: slice) -> list:
    ordered = sorted(chains.items(), key=lambda item: item[0].line.bounds[:2])
    total = sum(len(members) for _, members in ordered)
    batches, size = [[]], 0
    for chain, members in ordered:
        if size >= total / BATCHES:
            batches.append([])
            size = 0
        batches[-1].append((chain, members))
        size += len(members)
    SHARED["job"] = batches, index, obstacles
    with multiprocessing.get_context("fork").Pool(WORKERS) as pool:
        return pool.map(place_batch, range(len(batches))[part], chunksize=1)


def place_posts(posts: list, index: StreetIndex, obstacles: Obstacles, part: slice) -> tuple[list, list, list, Counter]:
    result = Counter()
    chains, loose = assign(posts, index)
    placed, wires = [], []
    for members, spans, counted in in_parallel(chains, index, obstacles, part):
        placed += members
        wires += spans
        result += counted
    placed = unique(placed, result)
    taken = Spots([member.post.final for member in placed])
    free = []
    for post in loose[part]:
        if not place_loose(post, index, obstacles):
            result["dropped_in_building_or_road"] += 1
        elif taken.within(post.final, SAME_SPOT_M):
            result["merged_across_streets"] += 1
        else:
            free.append(post)
    ends = {member.post.final for member in placed}
    result.update(posts_in_rows=len(placed), posts_loose=len(free))
    return placed, free, [span for span in wires if span[0] in ends and span[1] in ends], result
