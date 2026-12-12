// b1317a69b11072be, compute: 256-bucket 8-bit MSB radix histogram + exclusive prefix sum + scatter.
//
// Original shader contract ([256, 1, 1] thread group):
//   - Element indexing: computes `gid = (group << 8) + tid` where `group = SV_GroupID.x + ud[2].z`
//     (base group), i.e. `SV_DispatchThreadID.x`. `count = bufCount[ud[1].z]` (table 0 +0x40). Each
//     thread strides by +256 across `[gid, count)`.
//   - Intrinsic single-group (`group == 0`) contract:
//       * Clears group-shared histogram storage at `gid` (covers `hist[0..255]` only when `group == 0`).
//       * Accumulates the 256-bucket histogram strictly in group-shared memory (zero global atomics).
//       * Computes wave totals into group-shared memory and gates the 8-wave prefix scan (starting at 0)
//         on `gid == 0`, which holds only for `group == 0 && tid == 0` (any `group > 0` skips the scan).
//       * Writes per-bucket base offsets into group-shared memory and scatters directly into `bufOut`
//         using group-shared atomic increments with zero global/group offset.
//     Thus `group == 0` is an intrinsic precondition of the original shader itself (`SV_GroupID.x` and
//     `ud[2].z` appear in the root interface only because the source used `SV_DispatchThreadID.x`).
//     This replacement explicitly enforces `if (group != 0u) return;` uniformly before any group-shared
//     or buffer writes so hypothetical multi-group dispatches can never scatter into overlapping `bufOut`.
//   - Non-aliasing & synchronization contract: `bufIn` (table 0 +0x00, typed SRV `Buffer<float4>`)
//     and `bufOut` (table 0 +0x20, typed UAV `RWBuffer<float4>`) are distinct non-aliasing views.
//     All reads from `bufIn` and `bufCount` are read-only, and every store to `bufOut` occurs strictly
//     after the final group-shared barrier, so thread-group shared memory (TGSM) barriers suffice.
//
// Improvements over the translated DXIL:
//   1. Replaces the translator's 5 conservative device-scoped barriers
//      (`AllMemoryBarrierWithGroupSync`, DXIL barrier mode=11) with 3 TGSM-only
//      `GroupMemoryBarrierWithGroupSync` barriers (mode=9).
//   2. Hoists `bufIn` and `bufOut` descriptor-heap handles once outside both histogram and scatter
//      loops (the translation reloaded table_lists + createHandleFromHeap 3x per element).
//   3. Replaces the original 32-lane intra-wave scan + serial 7-iteration thread-0 sum with
//      a single wave scanning blocks of eight bins. No fixed wave width or mapping from
//      SV_GroupIndex to lane is required. There is no artificial 4096 loop cap.
//   4. Uniform early return when `group != 0u` or `count == 0u` (0 barriers, 0 TGSM traffic, and
//      no overlapping writes from any non-zero workgroup).
//   5. Preserves `MAX_ELEMENT` (134,217,727) clamping and uses `view_heap_layout.hlsli` (NULL_SLOT)
//      for 1M and 2M descriptor-heap builds.

#include "view_heap_layout.hlsli"

cbuffer UserData : register(b0, space0)
{
    uint4 ud[3]; // ud[1].y = table 0 (dw5), ud[1].z = count_idx (dw6), ud[2].z = base_group (dw10)
};

ByteAddressBuffer table_lists : register(t252, space1);

static const uint MAX_ELEMENT = 134217727u;

static const uint BUCKETS = 256u;
static const uint BLOCK_SIZE = 8u;
static const uint BLOCKS = BUCKETS / BLOCK_SIZE;
groupshared uint hist[BUCKETS];

uint table_slot(uint table_base, uint byte_off)
{
    return min(table_lists.Load(((table_base + byte_off) >> 5u) << 2u), NULL_SLOT);
}

[numthreads(256, 1, 1)]
void main(uint3 gid : SV_GroupID, uint tid : SV_GroupIndex)
{
    uint table0    = ud[1].y;
    uint count_idx = ud[1].z;
    uint group     = gid.x + ud[2].z;

    // Enforce single-group (`group == 0`) ownership uniformly before any LDS
    // or UAV traffic while keeping `ud[2].z` (`Other(260)` base_group) live.
    if (group != 0u)
        return;

    // Hoist count load; uniform early-exit if there are no elements to sort.
    RWBuffer<float4> bufCount = ResourceDescriptorHeap[table_slot(table0, 64u)];
    uint count = asuint(bufCount[min(count_idx, MAX_ELEMENT)].x);
    if (count == 0u)
        return;

    // Hoist input & output buffer handles once outside both inner loops.
    Buffer<float4>   bufIn  = ResourceDescriptorHeap[table_slot(table0, 0u)];
    RWBuffer<float4> bufOut = ResourceDescriptorHeap[table_slot(table0, 32u)];

    // Step 1: Clear 256-bucket TGSM histogram.
    hist[tid] = 0u;
    GroupMemoryBarrierWithGroupSync(); // Barrier #1 (TGSM)

    // Step 2: Build 8-bit MSB histogram across strided elements (`group == 0`, so `idx0 == tid`).
    for (uint i = tid; i < count; i += 256u)
    {
        uint val = asuint(bufIn[min(i, MAX_ELEMENT)].x);
        InterlockedAdd(hist[val >> 24u], 1u);
    }
    GroupMemoryBarrierWithGroupSync(); // Barrier #2 (TGSM)

    // Only the wave containing thread zero scans. Rank its active lanes rather than
    // assuming that consecutive group indices belong to the same wave. Each lane
    // reads and rewrites only its own eight bins; only register sums cross lanes.
    if (WaveActiveAnyTrue(tid == 0u))
    {
        uint rank = WavePrefixCountBits(true);
        uint width = WaveActiveCountBits(true);
        uint carry = 0u;
        [loop]
        for (uint first = 0u; first < BLOCKS; first += width)
        {
            uint block = first + rank;
            uint base = block * BLOCK_SIZE;
            uint sum = 0u;
            uint prefix[BLOCK_SIZE];
            if (block < BLOCKS)
            {
                [unroll]
                for (uint j = 0u; j < BLOCK_SIZE; ++j)
                {
                    prefix[j] = sum;
                    sum += hist[base + j];
                }
            }
            uint offset = carry + WavePrefixSum(sum);
            if (block < BLOCKS)
            {
                [unroll]
                for (uint j = 0u; j < BLOCK_SIZE; ++j)
                    hist[base + j] = offset + prefix[j];
            }
            // Only waves with fewer than 32 active lanes need another batch.
            if (first + width < BLOCKS)
                carry += WaveActiveSum(sum);
        }
    }
    GroupMemoryBarrierWithGroupSync(); // Publish all bucket offsets before scatter.

    // Step 4: Scatter elements into sorted 8-bit MSB buckets.
    for (uint i = tid; i < count; i += 256u)
    {
        float vf = bufIn[min(i, MAX_ELEMENT)].x;
        uint key = asuint(vf) >> 24u;
        uint pos;
        InterlockedAdd(hist[key], 1u, pos);
        // Matches the translation's single-component .x load and 4-channel broadcast
        // write (all four channels set to vf, write mask 15) on the typed RWBuffer<float4>.
        bufOut[min(pos, MAX_ELEMENT)] = float4(vf, vf, vf, vf);
    }
}
