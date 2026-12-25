// One small square for every tile that a shape reaches.
struct PartonTile { float2 at; uint shapes; uint soft; };
StructuredBuffer<PartonTile> parton_tiles : register(t0);
struct PartonCorner {
    float4 at : SV_Position;
    nointerpolation uint shapes : SHAPES;
    nointerpolation uint soft : SOFT;
};
PartonCorner parton_vertex(uint corner : SV_VertexID, uint index : SV_InstanceID) {
    PartonTile tile = parton_tiles[index];
    float2 at = (tile.at + float2(corner & 1, corner >> 1) * PARTON_TILE) * FramePixel / parton_size;
    PartonCorner result;
    result.at = float4(at.x * 2 - 1, 1 - at.y * 2, 0, 1);
    result.shapes = tile.shapes;
    result.soft = tile.soft;
    return result;
}
float parton_soft(PartonCorner tile) : SV_Target {
    return soft(tile.at.xy * parton_step, tile.soft);
}
Texture2D<float> parton_soft_layer : register(t0);
SamplerState parton_smooth : register(s0);
float4 parton_pixel(PartonCorner tile) : SV_Target {
    float2 p = tile.at.xy * parton_step;
    float layer = parton_soft_layer.SampleLevel(parton_smooth, p / parton_soft_size, 0);
    return effect(p, tile.shapes, layer);
}
