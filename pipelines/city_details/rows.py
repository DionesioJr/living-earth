import math
from collections import Counter, defaultdict
from dataclasses import dataclass

from posts import MEDIAN_LUMINAIRE, OPEN_PLACES, Post
from shapely.geometry import Point
from street_index import Chain, StreetIndex, beside, frame_at, plain, signed_offset

SEARCH_M = 30.0
FARTHEST_GAP_M = 7.0
FARTHEST_NAMED_GAP_M = 9.0
FARTHEST_OPEN_GAP_M = 1.5
OTHER_NAME_PENALTY_M = 6.0
SERVICE_PENALTY_M = 3.0
WINDOW_M = 90.0
WINDOW_POSTS = 6
ROW_SHARE = 0.3
ROW_POSTS = 3
ROW_DEPTH = 0.8
NOISE_M = 5.0
SHORTEST_RUN = 4
TWIN_REACH_M = (4.0, 45.0)
NARROWEST_MEDIAN_M = 0.7


@dataclass(eq=False)
class Member:
    post: Post
    chain: Chain
    along: float
    offset: float
    half: float
    side: float = 0.0
    two_rows: bool = False
    median_offset: float | None = None
    outer: float = 0.0


def best_street(post: Post, index: StreetIndex):
    best = None
    name = plain(post.address)
    for street, distance in index.near(post.point, SEARCH_M):
        if not street.drivable and street.kind != "pedestrian":
            continue
        gap = distance - street.half
        named = bool(street.name) and plain(street.name) == name
        farthest = FARTHEST_NAMED_GAP_M if named else FARTHEST_GAP_M
        if post.place in OPEN_PLACES:
            farthest = FARTHEST_OPEN_GAP_M
        if gap > farthest:
            continue
        score = abs(gap - 0.5) + (0 if named else OTHER_NAME_PENALTY_M)
        score += SERVICE_PENALTY_M if street.kind == "service" else 0
        if best is None or score < best[0]:
            best = score, street
    return best and best[1]


def assign(posts: list, index: StreetIndex) -> tuple[dict, list]:
    chains, loose = defaultdict(list), []
    for post in posts:
        street = best_street(post, index)
        if street is None:
            loose.append(post)
            continue
        chain = index.chain_of[id(street)]
        along, offset = signed_offset(chain.line, post.point)
        chains[chain].append(Member(post, chain, along, offset, street.half))
    return chains, loose


def twin_at(member: Member, index: StreetIndex):
    chain = member.chain
    if not chain.oneway or not chain.name:
        return None
    centre, (east, north) = frame_at(chain.line, member.along)
    spot = Point(centre)
    best = None
    for number in index.chain_tree.query(spot.buffer(TWIN_REACH_M[1])):
        other = index.chains[number]
        if other is chain or not other.oneway or plain(other.name) != plain(chain.name):
            continue
        along = other.line.project(spot)
        point, (other_east, other_north) = frame_at(other.line, along)
        lateral = math.dist(centre, point)
        parallel = abs(east * other_east + north * other_north) > 0.9
        across = east * (point[1] - centre[1]) - north * (point[0] - centre[0])
        if parallel and TWIN_REACH_M[0] <= lateral <= TWIN_REACH_M[1] and abs(across) > 0.9 * lateral:
            if best is None or lateral < best[0]:
                best = lateral, math.copysign(1.0, across), other, point
    if best is None:
        return None
    lateral, side, other, point = best
    half = min((distance, street.half) for street, distance in index.near(point, 3.0)
               if index.chain_of[id(street)] is other)[1]
    return lateral, side, half


def find_medians(members: list, index: StreetIndex) -> None:
    for member in members:
        found = twin_at(member, index)
        if found is None:
            continue
        lateral, side, half = found
        gap = lateral - member.half - half
        between = member.offset * side > 0 and abs(member.offset) < lateral
        central = any(kind == MEDIAN_LUMINAIRE for kind, _ in member.post.luminaires)
        if (between or central) and gap >= NARROWEST_MEDIAN_M:
            member.median_offset = side * (member.half + gap / 2)
            member.post.median = True
        else:
            member.outer = -side


def clipped(member: Member) -> float:
    return max(-member.half - NOISE_M, min(member.half + NOISE_M, member.offset))


def window_of(members: list, position: int) -> list:
    here = members[position]
    found = [member for member in members if abs(member.along - here.along) <= WINDOW_M]
    if len(found) < WINDOW_POSTS:
        found = sorted(members, key=lambda member: abs(member.along - here.along))[:WINDOW_POSTS]
    return found


def has_two_rows(window: list) -> bool:
    left = [clipped(member) for member in window if member.offset > 0]
    right = [clipped(member) for member in window if member.offset <= 0]
    if min(len(left), len(right)) < max(ROW_POSTS, ROW_SHARE * len(window)):
        return False
    depth = ROW_DEPTH * window[0].half
    return sum(left) / len(left) >= depth and -sum(right) / len(right) >= depth


def smooth(members: list) -> None:
    runs = []
    for member in members:
        if runs and runs[-1][0].side == member.side:
            runs[-1].append(member)
        else:
            runs.append([member])
    for number, run in enumerate(runs):
        if len(run) < SHORTEST_RUN and len(runs) > 1:
            neighbours = runs[max(number - 1, 0):number] + runs[number + 1:number + 2]
            longest = max(neighbours, key=len)
            if len(longest) > len(run):
                for member in run:
                    member.side = longest[0].side


def choose_sides(members: list) -> None:
    members.sort(key=lambda member: member.along)
    free = [member for member in members if member.median_offset is None and not member.outer]
    for position, member in enumerate(free):
        window = window_of(free, position)
        member.two_rows = has_two_rows(window)
        total = member.offset if member.two_rows else sum(map(clipped, window))
        member.side = math.copysign(1.0, total)
    smooth([member for member in free if not member.two_rows])
    for member in members:
        if member.median_offset is None and member.outer:
            member.side = member.outer
        elif member.median_offset is not None:
            member.side = 0.0


def row_summary(chains: dict) -> Counter:
    result = Counter()
    for members in chains.values():
        sided = [member for member in members if member.side]
        if len(members) < 5:
            continue
        if len(sided) < len(members) / 2:
            result["median"] += 1
            continue
        left = sum(member.side > 0 for member in sided) / len(sided)
        result["two_rows" if 0.1 < left < 0.9 else "one_row"] += 1
    return result


def position_of(member: Member, shift: float, outward: float) -> tuple:
    along = min(max(member.along + shift, 0.0), member.chain.line.length)
    if member.median_offset is not None:
        return beside(member.chain.line, along, member.median_offset)
    reach = member.half - 0.3 if member.chain.walkway else member.half + outward
    return beside(member.chain.line, along, member.side * reach)
