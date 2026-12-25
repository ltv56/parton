// One triangle that covers the whole frame.
float4 parton_vertex(uint id : SV_VertexID) : SV_Position {
    return float4(id == 2 ? 3 : -1, id == 1 ? 3 : -1, 0, 1);
}
float4 parton_pixel(float4 at : SV_Position) : SV_Target {
    return effect(at.xy * FramePixel);
}
