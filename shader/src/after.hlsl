// One small square for every tile that a shape reaches.
struct PartonTile { float2 at; uint shapes; };
StructuredBuffer<PartonTile> parton_tiles : register(t0);
struct PartonCorner { float4 at : SV_Position; nointerpolation uint shapes : SHAPES; };
PartonCorner parton_vertex(uint corner : SV_VertexID, uint index : SV_InstanceID) {
    PartonTile tile = parton_tiles[index];
    float2 at = (tile.at + float2(corner & 1, corner >> 1) * PARTON_TILE) * FramePixel / FrameSize;
    PartonCorner result;
    result.at = float4(at.x * 2 - 1, 1 - at.y * 2, 0, 1);
    result.shapes = tile.shapes;
    return result;
}
float4 parton_pixel(PartonCorner tile) : SV_Target {
    return effect(tile.at.xy * FramePixel, tile.shapes);
}
