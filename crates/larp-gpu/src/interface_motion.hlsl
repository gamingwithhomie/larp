// The title's interface plane carried to the time of a generated picture (`interface_motion.rs`).
// PASS, defined in front of this text, selects the pass:
//   0 TILES    per tile: what it is where no motion brings it (nothing, as it was, changed), and where its
//              content changed, the motion it came by, if one of the camera's brings it
//   1 VERIFY   per tile that changed: the motion most of the tiles around it came by, and whether that one
//              brings its content
//   2 LEFT     matches beside each other by different motions do not stay; a tile things went from changed by
//              no motion unless a match that stayed left it behind
//   3, 4 ROWS, COLUMNS  what changed by no motion spoils the matches and the unchanged tiles it touches, as far
//              as a row (3) or a column (4) of tiles goes
//   5 SETTLED  whether that reached all it touches, and whether all that changed was looked at
//   6 REACH    per tile: the motions of the matches that land in it, or lie beside it, at the picture's time
//   7 CARRY    per pixel: what leaves, what arrives, and the rest as the later plane has it
//
// What the title pins to the world it draws as it is, where the camera sees its point: between two frames the
// whole of it moves by one step, and is not turned or stretched as the scene is. A motion is that step: what is
// at p in the later frame was at p + motion in the earlier one. The camera's motion gives the steps to look for:
// what is one over w away comes to p from earlier(p, w), w = 0 being the camera's turn alone and larger ones
// adding its travel; a thing's own step is that of its point, which is near the one of each of its places.
// Values are the planes' as stored, their colours weighted by their alpha.
//
// A thread's time goes by the reads it makes one after another, and a pass's by its slowest thread: what a tile
// has to look through is shared out among the threads of a group, and a condition that saves reads is a branch.
// A tile that changed costs some thousand reads: of a frame that changed in more tiles than `most_changed` only
// so many are looked at, and nothing is carried.

cbuffer Constants : register(b0) {
    uint2 size;      // the plane's, in pixels
    uint2 tiles;     // its tiles
    float4 to_x;     // the earlier frame's pixel of (u, v, 1) and w, before the division by to_q's
    float4 to_y;
    float4 to_q;
    float w_most;    // the largest w tried
    float line_px;   // the longest way a place comes from between w = 0 and w_most, in pixels
    uint depths;     // the w's tried
    float grow;      // past the fine ones, each offset along the line is this many times the one before; 0: even
    float time;      // of the generated picture, from the earlier frame (0) to the later one (1)
    uint reach;      // the tiles around one a match can land in it from; LEFT: can have left it from
    uint most_changed;  // the tiles that may have changed for the frame to be looked through
    uint unused;
};

Texture2D<float4> earlier_plane : register(t0);
Texture2D<float4> later_plane : register(t1);
// Per tile. `matched`: the motion it came by, as TILES found it; after VERIFY, in its first column, whether a
// row of tiles holds a match (and UNSETTLED in the first of them). `kept`: the tile's state, or the motion it is
// carried by. `landing`: how well the tile's content says the motion each way, and its state as TILES found
// it; after VERIFY, the motions that land in it.
Texture2D<uint> matched : register(t2);
Texture2D<uint> kept : register(t3);
Texture2D<uint4> landing : register(t4);
RWTexture2D<uint> matched_out : register(u0);
RWTexture2D<uint> kept_out : register(u1);
RWTexture2D<uint4> landing_out : register(u2);
RWTexture2D<float4> carried : register(u3);
// In its one place: the tiles that changed, as TILES counts them.
RWTexture2D<uint> changes : register(u4);
SamplerState between_texels : register(s0);

static const int TILE = 16;
// The first offsets along the line stand a pixel apart (the Rust side's FINE).
static const uint FINE = 32;
// A tile's state where it is no motion: nothing in it, as it was, changed by none of the motions, by one that
// did not stay, or by none of them and only in that something went from it; as it was and touching what changed
// by no motion; nothing in it where something was. And of the frame, not of a tile: what changed by no motion
// has not reached all it touches.
static const uint NONE = 0;
static const uint STILL = 1;
static const uint CHANGED = 2;
static const uint DROPPED = 3;
static const uint GONE = 4;
static const uint SPOILT = 6;
static const uint UNSETTLED = 7;
static const uint VACATED = 8;
// From here on a value is a motion: each way in 32nds of a pixel, from 1024 pixels back.
static const uint MOTIONS = 0x10000;
// Of a tile's sum of values: the change in place below which it is as it was, the difference a match
// may leave, and how much of the change in place it may leave.
static const float T_CHANGED = 0.10;
static const float T_MATCH = 0.25;
static const float T_BETTER = 0.5;
// Of the alpha that went from a tile: how much may have come for it to be one that things only went from.
static const float T_CAME = 0.1;
// Pixels a tile has to come from away for its match to count.
static const float T_MOVED = 0.75;
// A thing's point is not its tile's centre, and the title may draw it on whole pixels: pixels apart of the steps
// tried around the one the camera's motion gives a tile's centre, pixels the best of them may be fitted by (the
// one the tiles around came by: by less), and the times the fit is bettered.
static const float SPACE = 1.25;
static const float T_FIT = 1.5;
static const float T_REFIT = 0.75;
static const int FITS = 3;
// Pixels within which two motions are one, and within which a tile whose content does not say how far it came
// one way (an edge) agrees with another's motion that way.
static const float T_ONE = 1.0;
static const float T_ALONG = 6.0;
// Of a tile's sum of values, for each pixel a step tried is from its distance's own: what it has to leave less
// to be taken for it.
static const float T_NEARER = 0.004;
// Tiles around one whose matches are one thing's with its own, and around a tile what spoils touches.
static const int AROUND = 2;
static const int WINDOW = 2 * AROUND + 1;
// Tiles from a tile's centre within which a match lands in it.
static const float T_LANDS = 2.25;
// Differences of values: a pixel as it was, two that are one, two surroundings that are one.
static const float T_STILL = 0.02;
static const float T_NEAR = 0.10;
static const float T_AROUND = 0.16;

bool inside(float2 p) {
    return all(p >= 0.0) && all(p < float2(size));
}

float4 earlier_at(float2 p) {
    if (!inside(p)) {
        return 0.0;
    }
    return earlier_plane.SampleLevel(between_texels, p / float2(size), 0);
}

float4 later_at(float2 p) {
    if (!inside(p)) {
        return 0.0;
    }
    return later_plane.SampleLevel(between_texels, p / float2(size), 0);
}

float4 earlier_around(float2 p) {
    float4 all_of = 0.0;
    for (int y = -1; y <= 1; y++) {
        for (int x = -1; x <= 1; x++) {
            all_of += earlier_at(p + float2(x, y));
        }
    }
    return all_of / 9.0;
}

float4 later_around(float2 p) {
    float4 all_of = 0.0;
    for (int y = -1; y <= 1; y++) {
        for (int x = -1; x <= 1; x++) {
            all_of += later_at(p + float2(x, y));
        }
    }
    return all_of / 9.0;
}

float most(float4 v) {
    return max(max(v.x, v.y), max(v.z, v.w));
}

float sum(float4 v) {
    return v.x + v.y + v.z + v.w;
}

bool moves(uint state) {
    return state >= MOTIONS;
}

uint motion_as(float2 motion) {
    int2 steps = clamp(int2(round(motion * 32.0)) + 32768, 1, 65535);
    return uint(steps.x) << 16 | uint(steps.y);
}

float2 motion_of(uint state) {
    return (float2(state >> 16, state & 0xFFFF) - 32768.0) / 32.0;
}

bool same_motion(float2 a, float2 b) {
    return distance(a, b) <= T_ONE;
}

bool spoils(uint state) {
    return state == DROPPED || state == CHANGED || state == SPOILT;
}

bool spoilable(uint state) {
    return moves(state) || state == STILL;
}

float2 centre(int2 tile) {
    return float2(tile * TILE) + 0.5 * TILE;
}

#if PASS == 0 || PASS == 1

// One group a tile, its threads sharing the work, and the first of them putting together what each found. Each
// first reads one of the tile's places. TILES: each then tries one step, and then, with the best of them, fits
// the step to its own place and looks at the place its own came from. VERIFY, only in a tile that changed: the
// first threads each ask the tiles around about the motion one of them came by, and each then tries the one most
// came by at its own place.
groupshared float4 taps[64];
groupshared float hads[64];
groupshared float rims[64];
groupshared float4 soft[64];
groupshared float costs[64];
groupshared float4 pulls[64];
groupshared float2 turns[64];
groupshared float lasts[64];
groupshared float behind[64];
// The first thread's, for all of them: what the tile holds and its change in place; whether it is looked at; the
// step to fit, and the step as fitted.
groupshared float2 whole;
groupshared uint looked_at;
groupshared float2 first_step;
groupshared float2 fitted;
#if PASS == 1
// A motion the tiles around could have come by, and how many of them, for each of them asked about; and the
// one most came by.
groupshared float3 votes[64];
groupshared uint given_to_all;
#endif

float2 earlier(float2 p, float w) {
    float3 at = float3(p, 1.0);
    float q = dot(to_q.xyz, at) + w * to_q.w;
    if (q <= 1e-6) {
        return float2(-1e6, -1e6);
    }
    return float2(dot(to_x.xyz, at) + w * to_x.w, dot(to_y.xyz, at) + w * to_y.w) / q;
}

// The planes as the search compares them: the weighted mean of the pixels around a place, over three each way
// where the place is a pixel's centre. A thin stroke that moved by a part of a pixel is alike in the two.
float4 later_soft(float2 p) {
    return 0.5 * (later_at(p - 0.5) + later_at(p + 0.5));
}

float4 earlier_soft(float2 p) {
    return 0.5 * (earlier_at(p - 0.5) + earlier_at(p + 0.5));
}

float w_of(uint k) {
    if (depths <= 1) {
        return 0.0;
    }
    float along = line_px * float(k) / float(depths - 1);
    if (grow > 0.0) {
        along = k < FINE ? float(k) : float(FINE) * pow(grow, float(k - FINE));
    }
    return along / line_px * w_most;
}

// The steps tried each way around a distance's own, that one in their middle: the fewer distances there are to
// try, the more.
uint side() {
    return depths <= 1 ? 7 : depths <= 2 ? 5 : depths <= 7 ? 3 : 1;
}

// What the k-th step tried is from its distance's own.
float2 around_of(uint k) {
    uint each_way = side();
    uint nth = k % (each_way * each_way);
    return SPACE * (float2(nth % each_way, nth / each_way) - 0.5 * float(each_way - 1));
}

// The k-th step tried for a tile: the one the camera's motion gives its centre at a distance, or one around it.
float2 step_of(int2 tile, uint k) {
    float2 here = centre(tile);
    return earlier(here, w_of(k / (side() * side()))) - here + around_of(k);
}

// What a tile's content differs by from what a step brings to it, over every other pixel each way (the last
// tiles reach past the planes' edges: those places are left out).
float cost(int2 tile, float2 motion) {
    float all_of = 0.0;
    [loop]
    for (int i = 0; i < 64; i++) {
        int2 at = tile * TILE + int2(i % 8, i / 8) * 2;
        if (any(at >= int2(size))) {
            continue;
        }
        all_of += sum(abs(soft[i] - earlier_soft(float2(at) + 0.5 + motion)));
    }
    return all_of;
}

#if PASS == 1

// Whether a tile that says it came by `its` could have come by `motion`: they are one as far as the tile's
// content says, each way (`how`: along an edge it says nothing), and not far apart at all.
bool agrees(float2 its, float3 how, float2 motion) {
    float2 off = motion - its;
    float apart = how.x * off.x * off.x + 2.0 * how.y * off.x * off.y + how.z * off.y * off.y;
    return apart <= T_ONE * T_ONE * 0.5 * (how.x + how.z) && length(off) <= T_ALONG;
}

// How many of the tiles around `tile` could have come by this motion, and into `mean` what they say together:
// each as far as its content says, each way.
int said(int2 tile, float2 motion, out float2 mean) {
    int by = 0;
    float2 all_of = 0.0;
    float3 pull = 0.0;
    float2 pulled = 0.0;
    [loop]
    for (int b = 0; b < WINDOW * WINDOW; b++) {
        int2 other = tile + int2(b % WINDOW, b / WINDOW) - AROUND;
        if (any(other < 0) || any(other >= int2(tiles))) {
            continue;
        }
        uint with = matched.Load(int3(other, 0));
        float2 its = motion_of(with);
        float3 how = asfloat(landing.Load(int3(other, 0)).xyz);
        if (moves(with) && agrees(its, how, motion)) {
            by++;
            all_of += its;
            pull += how;
            pulled += float2(how.x * its.x + how.y * its.y, how.y * its.x + how.z * its.y);
        }
    }
    all_of /= float(max(by, 1));
    float damp = 0.02 * (pull.x + pull.z) + 1e-9;
    float xx = pull.x + damp;
    float yy = pull.z + damp;
    float xy = pull.y;
    pulled += damp * all_of;
    mean = float2(yy * pulled.x - xy * pulled.y, xx * pulled.y - xy * pulled.x) / (xx * yy - xy * xy);
    return by;
}

#endif

[numthreads(64, 1, 1)]
void main(uint3 group : SV_GroupID, uint index : SV_GroupIndex) {
    int2 tile = int2(group.xy);
    int2 at = tile * TILE + int2(index % 8, index / 8) * 2;
    bool real = all(at < int2(size));
    float2 place = float2(at) + 0.5;
#if PASS == 0
    bool wanted = true;
#else
    // Only a tile that changed is looked at: the others stay as TILES found them.
    uint found = landing.Load(int3(tile, 0)).w;
    bool wanted = found == CHANGED || found == GONE;
    // A thing moves by one step, and its tiles found it each a little off, or found another that does as well:
    // each of the first threads takes what one of the tiles around came by (the middle one of them: the tile
    // itself) and asks how many of them could have come by it.
    float3 vote = 0.0;
    int2 asked = tile + int2(index % WINDOW, index / WINDOW) - AROUND;
    [branch]
    if (wanted && index < WINDOW * WINDOW && all(asked >= 0) && all(asked < int2(tiles))) {
        uint its = matched.Load(int3(asked, 0));
        [branch]
        if (moves(its)) {
            float2 mean;
            int by = said(tile, motion_of(its), mean);
            vote = float3(mean, by);
        }
    }
    votes[index] = vote;
#endif
    // What it holds, what that differs by from the plane before, and the alpha that went and came.
    float4 tap = 0.0;
    float had_here = 0.0;
    [branch]
    if (wanted && real) {
        float4 now = later_plane.Load(int3(at, 0));
        float4 was = earlier_plane.Load(int3(at, 0));
        tap = float4(sum(abs(now)), sum(abs(now - was)), max(was.a - now.a, 0.0), max(now.a - was.a, 0.0));
        had_here = sum(abs(was));
    }
    taps[index] = tap;
    hads[index] = had_here;
    // What the tile holds on the plane's outermost pixels: a side of the plane to each sixteen threads.
    int2 rim = tile * TILE;
    int nth = int(index % 16);
    bool outermost;
    if (index < 16) {
        rim.y += nth;
        outermost = tile.x == 0;
    } else if (index < 32) {
        rim = int2(int(size.x) - 1, rim.y + nth);
        outermost = tile.x == int(tiles.x) - 1;
    } else if (index < 48) {
        rim.x += nth;
        outermost = tile.y == 0;
    } else {
        rim = int2(rim.x + nth, int(size.y) - 1);
        outermost = tile.y == int(tiles.y) - 1;
    }
    float on_rim = 0.0;
    [branch]
    if (wanted && outermost && all(rim < int2(size))) {
        on_rim = sum(abs(later_plane.Load(int3(rim, 0))));
    }
    rims[index] = on_rim;
    GroupMemoryBarrierWithGroupSync();
    uint i;
    float cut = 0.0;
#if PASS == 0
    uint state = NONE;
#else
    uint state = found;
#endif
    [branch]
    if (index == 0) {
        float4 all_of = 0.0;
        float had = 0.0;
        for (i = 0; i < 64; i++) {
            all_of += taps[i];
            had += hads[i];
            cut += rims[i];
        }
        float went = all_of.z;
        float came = all_of.w;
        bool changed = all_of.x > 0.0 && all_of.y > T_CHANGED * all_of.x;
#if PASS == 0
        // The tile as it is where no motion brings it: nothing in it (where something was, or not), as it was, or
        // changed, by what came or only in that something went.
        state = had > 0.0 ? VACATED : NONE;
        if (all_of.x > 0.0) {
            state = STILL;
        }
        if (changed) {
            state = went > 0.0 && came <= T_CAME * went ? GONE : CHANGED;
        }
#endif
        whole = all_of.xy;
#if PASS == 0
        // The tiles that changed are counted, and past the most a frame is looked through for, not looked at.
        uint before = 0;
        [branch]
        if (changed) {
            InterlockedAdd(changes[int2(0, 0)], 1, before);
        }
        looked_at = changed && before < most_changed ? 1 : 0;
#else
        // The motion most of the tiles around came by: the tile's own, where as many came by it as by any
        // other.
        float3 taken = votes[AROUND * WINDOW + AROUND];
        for (i = 0; i < WINDOW * WINDOW; i++) {
            if (votes[i].z > taken.z) {
                taken = votes[i];
            }
        }
        given_to_all = taken.z > 0.0 ? motion_as(taken.xy) : NONE;
        looked_at = wanted && taken.z > 0.0 ? 1 : 0;
#endif
    }
    GroupMemoryBarrierWithGroupSync();
    bool looked = looked_at != 0;
#if PASS == 1
    uint given = given_to_all;
#endif
    float held = whole.x;
    float in_place = whole.y;
    float4 softly = 0.0;
    [branch]
    if (looked && real) {
        softly = later_soft(place);
    }
    soft[index] = softly;
    GroupMemoryBarrierWithGroupSync();
    float least = 0.0;
#if PASS == 0
    float reach_of_fit = T_FIT;
    float tried = 1e30;
    uint steps = depths * side() * side();
    [branch]
    if (looked && index < steps) {
        tried = cost(tile, step_of(tile, index));
    }
    costs[index] = tried;
    GroupMemoryBarrierWithGroupSync();
    [branch]
    if (index == 0) {
        // Of steps that bring the content as well, the one nearest the camera's own is taken.
        uint best = 0;
        float least_far = 1e30;
        least = 1e30;
        for (i = 0; looked && i < steps; i++) {
            float far = costs[i] + T_NEARER * held * length(around_of(i));
            if (far < least_far) {
                least_far = far;
                least = costs[i];
                best = i;
            }
        }
        first_step = step_of(tile, best);
        fitted = first_step;
    }
#else
    float reach_of_fit = T_REFIT;
    float tried = 0.0;
    [branch]
    if (looked && real) {
        tried = sum(abs(soft[index] - earlier_soft(place + motion_of(given))));
    }
    costs[index] = tried;
    GroupMemoryBarrierWithGroupSync();
    [branch]
    if (index == 0) {
        for (i = 0; looked && i < 64; i++) {
            least += costs[i];
        }
        first_step = motion_of(given);
        fitted = first_step;
    }
#endif
    GroupMemoryBarrierWithGroupSync();
    // The thing's own step is near that one: the one that takes the tile's content to the earlier plane's best,
    // found from how the earlier plane changes around where the step so far ends.
    float2 first = first_step;
    float2 motion = first;
    float4 all_pull = 0.0;
    [unroll]
    for (int fit = 0; fit < FITS; fit++) {
        float4 pull = 0.0;
        float2 turn = 0.0;
        [branch]
        if (looked && real) {
            float2 from = place + motion;
            float4 off = soft[index] - earlier_soft(from);
            float4 by_x = 0.5 * (earlier_soft(from + float2(1.0, 0.0)) - earlier_soft(from - float2(1.0, 0.0)));
            float4 by_y = 0.5 * (earlier_soft(from + float2(0.0, 1.0)) - earlier_soft(from - float2(0.0, 1.0)));
            pull = float4(dot(by_x, by_x), dot(by_x, by_y), dot(by_y, by_y), 0.0);
            turn = float2(dot(by_x, off), dot(by_y, off));
        }
        pulls[index] = pull;
        turns[index] = turn;
        GroupMemoryBarrierWithGroupSync();
        [branch]
        if (index == 0 && looked) {
            all_pull = 0.0;
            float2 all_turn = 0.0;
            for (i = 0; i < 64; i++) {
                all_pull += pulls[i];
                all_turn += turns[i];
            }
            // Along an edge nothing says how far: that way the step stays as it is.
            float damp = 0.05 * (all_pull.x + all_pull.z) + 1e-9;
            float xx = all_pull.x + damp;
            float yy = all_pull.z + damp;
            float xy = all_pull.y;
            float2 more = float2(yy * all_turn.x - xy * all_turn.y, xx * all_turn.y - xy * all_turn.x) / (xx * yy - xy * xy);
            float long_way = length(more);
            if (long_way > 1.0) {
                more /= long_way;
            }
            float2 off_first = motion + more - first;
            long_way = length(off_first);
            if (long_way > reach_of_fit) {
                off_first *= reach_of_fit / long_way;
            }
            fitted = first + off_first;
        }
        GroupMemoryBarrierWithGroupSync();
        motion = fitted;
    }
    // What moved here is no longer where it came from: a place that holds what it held is one of several
    // alike (or the inside of a thing of one value), and what is here need not have come from it.
    float last = 0.0;
    float there = 0.0;
    [branch]
    if (looked && real) {
        float2 from = place + motion;
        last = sum(abs(soft[index] - earlier_soft(from)));
        [branch]
        if (taps[index].x > 0.0) {
            there = sum(abs(later_at(from) - earlier_at(from)));
        }
    }
    lasts[index] = last;
    behind[index] = there;
    GroupMemoryBarrierWithGroupSync();
    if (index != 0) {
        return;
    }
    float fit_left = 0.0;
    float left = 0.0;
    for (i = 0; looked && i < 64; i++) {
        fit_left += lasts[i];
        left += behind[i];
    }
    if (fit_left < least) {
        least = fit_left;
    } else {
        motion = first;
    }
    // What the plane's edge cuts is not all there to be carried.
    bool brought = looked && cut <= 0.0 && least <= T_MATCH * held && least < T_BETTER * in_place;
#if PASS == 0
    // The tile says what it came by only where it is sure of it, and with it how well its content says so each
    // way (along an edge it does not); and what it is where no motion brings it.
    matched_out[group.xy] = brought && length(motion) >= T_MOVED && left > T_CHANGED * held ? motion_as(motion) : NONE;
    landing_out[group.xy] = uint4(asuint(all_pull.xyz), state);
#else
    // The inside of a thing that moved, an edge the step could slide along, a line of letters alike: what the
    // tiles around came by is what such a tile came by, where it brings its content. It goes by their step, not
    // by its own fit of it, so that a thing's tiles go as one.
    if (brought) {
        state = given;
    }
    kept_out[group.xy] = state;
#endif
}

#elif PASS == 2

// Matches around each other that took different motions are not one thing carried whole: such a match does not
// stay (and spoils the others, in the passes after this one). What went from a tile is where a match that stayed
// has it now: the tile that match came from. Anything else that went changed by no motion. The tiles are read
// and written in place: a match is only ever written as one that did not stay, which is what either read of it
// comes to.
[numthreads(8, 8, 1)]
void main(uint3 id : SV_DispatchThreadID) {
    if (any(id.xy >= tiles)) {
        return;
    }
    int2 tile = int2(id.xy);
    uint own = kept_out[id.xy];
    int x;
    int y;
    if (moves(own)) {
        bool one = true;
        for (y = -AROUND; y <= AROUND; y++) {
            for (x = -AROUND; x <= AROUND; x++) {
                int2 at = tile + int2(x, y);
                if (!one || any(at < 0) || any(at >= int2(tiles))) {
                    continue;
                }
                uint there = kept_out[at];
                one = !moves(there) || same_motion(motion_of(there), motion_of(own));
            }
        }
        if (!one) {
            kept_out[id.xy] = DROPPED;
        }
        return;
    }
    if (own != GONE && own != VACATED) {
        return;
    }
    // Where nothing is left in the tile, the tile beside a match will do: the inside of a thing of one value is as
    // it was, and no match. What is left in a tile that things went from has to be the match's own.
    float2 here = centre(tile);
    float near = own == VACATED ? 2.0 * float(TILE) : float(TILE);
    bool left = false;
    int span = int(reach);
    [loop]
    for (y = -span; y <= span; y++) {
        [loop]
        for (x = -span; x <= span; x++) {
            int2 at = tile + int2(x, y);
            if (left || any(at < 0) || any(at >= int2(tiles))) {
                continue;
            }
            uint there = kept_out[at];
            if (moves(there)) {
                float2 off = abs(centre(at) + motion_of(there) - here);
                left = max(off.x, off.y) < near;
            }
        }
    }
    if (!left) {
        kept_out[id.xy] = CHANGED;
    }
}

#elif PASS == 3 || PASS == 4

// One group a row (3) or a column (4) of tiles. Its threads first read, for each tile of the line, whether
// something within AROUND lines of it spoils and whether the tile can be spoilt; one of them then walks the line
// there and back, spoiling what lies within AROUND tiles of what spoils and going on from it; and they write
// what was spoilt. The tiles are read and written in place: what another line's group has just spoilt may or
// may not be seen, and what is spoilt is never taken back. A row's group also says, in the first column of
// `matched`, whether the row is left with a match.
static const uint LINE = 1024;
groupshared uint line_of[LINE];

int2 on_line(int along, int across) {
#if PASS == 3
    return int2(along, across);
#else
    return int2(across, along);
#endif
}

[numthreads(64, 1, 1)]
void main(uint3 group : SV_GroupID, uint index : SV_GroupIndex) {
#if PASS == 3
    int across = int(group.y);
    int long_of = int(min(tiles.x, LINE));
    int lines = int(tiles.y);
#else
    int across = int(group.x);
    int long_of = int(min(tiles.y, LINE));
    int lines = int(tiles.x);
#endif
    int along;
    [loop]
    for (along = int(index); along < long_of; along += 64) {
        uint bits = 0;
        for (int k = -AROUND; k <= AROUND; k++) {
            int other = across + k;
            if (other < 0 || other >= lines) {
                continue;
            }
            uint state = kept_out[on_line(along, other)];
            if (spoils(state)) {
                bits |= 1;
            }
            if (k == 0 && spoilable(state)) {
                bits |= 2;
            }
            if (k == 0 && moves(state)) {
                bits |= 8;
            }
        }
        line_of[along] = bits;
    }
    GroupMemoryBarrierWithGroupSync();
    if (index == 0) {
        int since = AROUND + 1;
        [loop]
        for (along = 0; along < long_of; along++) {
            uint bits = line_of[along];
            since = (bits & 1) != 0 ? 0 : since + 1;
            if (since <= AROUND && (bits & 2) != 0) {
                line_of[along] = bits | 4;
                since = 0;
            }
        }
        since = AROUND + 1;
        bool match = false;
        [loop]
        for (along = long_of - 1; along >= 0; along--) {
            uint bits = line_of[along];
            since = (bits & 5) != 0 ? 0 : since + 1;
            if (since <= AROUND && (bits & 2) != 0) {
                bits |= 4;
                line_of[along] = bits;
                since = 0;
            }
            match = match || (bits & 12) == 8;
        }
#if PASS == 3
        // For REACH: whether the row still holds a match (the columns after this may yet spoil it).
        matched_out[int2(0, across)] = match ? STILL : NONE;
#endif
    }
    GroupMemoryBarrierWithGroupSync();
    [loop]
    for (along = int(index); along < long_of; along += 64) {
        if ((line_of[along] & 4) != 0) {
            int2 at = on_line(along, across);
            kept_out[at] = moves(kept_out[at]) ? DROPPED : SPOILT;
        }
    }
}

#elif PASS == 5

// A tile that can be spoilt beside one that spoils: the rows and columns did not reach it, and what of the plane
// would still be carried is not known to be whole. Said in the first tile of `matched`, over what the rows
// said of the first row: nothing of the frame is carried then. (Several threads may say so: all the same.)
[numthreads(8, 8, 1)]
void main(uint3 id : SV_DispatchThreadID) {
    if (any(id.xy >= tiles)) {
        return;
    }
    int2 tile = int2(id.xy);
    // Where more tiles changed than were looked at, nothing is known of the rest: nothing of the frame is
    // carried either. The count starts anew for the frame after.
    if (all(tile == 0)) {
        if (changes[int2(0, 0)] > most_changed) {
            matched_out[int2(0, 0)] = UNSETTLED;
        }
        changes[int2(0, 0)] = 0;
    }
    if (!spoilable(kept.Load(int3(tile, 0)))) {
        return;
    }
    bool beside = false;
    for (int y = -AROUND; y <= AROUND; y++) {
        for (int x = -AROUND; x <= AROUND; x++) {
            int2 at = tile + int2(x, y);
            if (beside || any(at < 0) || any(at >= int2(tiles))) {
                continue;
            }
            beside = spoils(kept.Load(int3(at, 0)));
        }
    }
    if (beside) {
        matched_out[int2(0, 0)] = UNSETTLED;
    }
}

#elif PASS == 6

[numthreads(8, 8, 1)]
void main(uint3 id : SV_DispatchThreadID) {
    if (any(id.xy >= tiles)) {
        return;
    }
    int2 tile = int2(id.xy);
    float2 here = centre(tile);
    uint4 slots = NONE;
    int filled = 0;
    // Nothing of a frame is carried where what stays of it is not known to be whole.
    int span = matched.Load(int3(0, 0, 0)) == UNSETTLED ? -1 : int(reach);
    [loop]
    for (int y = -span; y <= span; y++) {
        int row = tile.y + y;
        bool holds = false;
        [branch]
        if (filled < 4 && row >= 0 && row < int(tiles.y)) {
            holds = matched.Load(int3(0, row, 0)) != NONE;
        }
        [branch]
        if (holds) {
            [loop]
            for (int x = -span; x <= span; x++) {
                int2 at = int2(tile.x + x, row);
                uint state = NONE;
                [branch]
                if (filled < 4 && at.x >= 0 && at.x < int(tiles.x)) {
                    state = kept.Load(int3(at, 0));
                }
                if (!moves(state)) {
                    continue;
                }
                float2 motion = motion_of(state);
                float2 off = abs(centre(at) + (1.0 - time) * motion - here);
                bool beside = max(abs(x), abs(y)) <= 1;
                if (!beside && max(off.x, off.y) > T_LANDS * TILE) {
                    continue;
                }
                bool known = (filled > 0 && same_motion(motion_of(slots.x), motion))
                    || (filled > 1 && same_motion(motion_of(slots.y), motion))
                    || (filled > 2 && same_motion(motion_of(slots.z), motion));
                if (known) {
                    continue;
                }
                if (filled == 0) {
                    slots.x = state;
                } else if (filled == 1) {
                    slots.y = state;
                } else if (filled == 2) {
                    slots.z = state;
                } else {
                    slots.w = state;
                }
                filled++;
            }
        }
    }
    landing_out[id.xy] = slots;
}

#else

// Whether the tile at p matched by this motion (`own`), or it or one beside it did (`beside`).
void matched_at(float2 p, float2 motion, out bool own, out bool beside) {
    own = false;
    beside = false;
    if (inside(p)) {
        int2 tile = int2(p) / TILE;
        uint here = kept.Load(int3(tile, 0));
        own = moves(here) && same_motion(motion_of(here), motion);
        beside = own;
        for (int y = -1; y <= 1; y++) {
            for (int x = -1; x <= 1; x++) {
                int2 at = tile + int2(x, y);
                if (beside || any(at < 0) || any(at >= int2(tiles))) {
                    continue;
                }
                uint there = kept.Load(int3(at, 0));
                beside = moves(there) && same_motion(motion_of(there), motion);
            }
        }
    }
}

// Whether the tile at p lists this motion among those that land in it.
bool lands_at(float2 p, float2 motion) {
    uint4 there = landing.Load(int3(int2(p) / TILE, 0));
    return (moves(there.x) && same_motion(motion_of(there.x), motion))
        || (moves(there.y) && same_motion(motion_of(there.y), motion))
        || (moves(there.z) && same_motion(motion_of(there.z), motion))
        || (moves(there.w) && same_motion(motion_of(there.w), motion));
}

// Whether what the earlier plane has at p, `around` it, is the thing's own: by the later frame it is where the
// motion takes it, in a tile that matched or beside one, and that place is not as it was.
bool went_by(float2 p, float2 motion, float4 around) {
    float2 to = p - motion;
    bool own;
    bool beside;
    matched_at(to, motion, own, beside);
    if (!own && !beside) {
        return false;
    }
    bool still_there = most(abs(later_at(to) - earlier_at(to))) <= T_STILL;
    return !still_there && most(abs(later_around(to) - around)) <= T_AROUND;
}

[numthreads(8, 8, 1)]
void main(uint3 id : SV_DispatchThreadID) {
    if (any(id.xy >= size)) {
        return;
    }
    int2 place = int2(id.xy);
    float4 now = later_plane.Load(int3(place, 0));
    uint4 listed = landing.Load(int3(place / TILE, 0));
    float4 result = now;
    if (any(listed >= MOTIONS)) {
        float2 here = float2(place) + 0.5;
        float4 was = earlier_plane.Load(int3(place, 0));
        bool still_here = most(abs(now - was)) <= T_STILL;
        float4 around = later_around(here);
        bool away = false;
        float2 away_by = 0.0;
        bool got = false;
        float4 arrived = 0.0;
        float least = 1e30;
        [loop]
        for (int i = 0; i < 4; i++) {
            if (!moves(listed[i])) {
                continue;
            }
            float2 motion = motion_of(listed[i]);
            // What is here leaves where it came by this motion, and only where the place it is at
            // by the picture's time lists the motion: there it is drawn.
            bool leaves = false;
            if (most(now) > 0.0) {
                bool own;
                bool beside;
                matched_at(here, motion, own, beside);
                if ((own || (beside && !still_here)) && most(abs(around - earlier_around(here + motion))) <= T_AROUND) {
                    float2 to = here + (1.0 - time) * motion;
                    leaves = true;
                    if (inside(to)) {
                        leaves = lands_at(to, motion);
                    }
                }
            }
            if (leaves && !away) {
                away_by = motion;
            }
            away = away || leaves;
            // What is here at the picture's time: the later frame's, from as far ahead as it has
            // still to go.
            float2 source = here - (1.0 - time) * motion;
            float4 brought = later_at(source);
            if (most(brought) <= 0.0) {
                continue;
            }
            float miss = most(abs(later_around(source) - earlier_around(source + motion)));
            if (miss > T_AROUND || miss >= least) {
                continue;
            }
            bool own_there;
            bool beside_there;
            matched_at(source, motion, own_there, beside_there);
            bool still_there = most(abs(brought - earlier_at(source))) <= T_STILL;
            if (own_there || (beside_there && (!still_there || !still_here || leaves))) {
                arrived = brought;
                least = miss;
                got = true;
            }
        }
        // What arrives where nothing left is drawn only where it differs from what is there: the plane's own
        // values stay where both say the same. Where a thing left and nothing arrives, the place shows what the
        // earlier plane has there, unless that is the thing itself.
        float4 under = now;
        if (away && (got || !still_here)) {
            under = 0.0;
            if (!got && most(was) > 0.0 && !went_by(here, away_by, earlier_around(here))) {
                under = was;
            }
        }
        result = under;
        if (got && (away || most(abs(arrived - under)) > T_NEAR)) {
            result = arrived + under * (1.0 - arrived.a);
        }
    }
    carried[id.xy] = result;
}

#endif
