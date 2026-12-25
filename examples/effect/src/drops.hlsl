// Round shapes that melt together where they are close, with one shadow below all of them.

// The same order as `App::draw` in main.rs.
cbuffer App : register(b1) {
    float4 Fill;
    float Dark;
    float Below;
    float Wide;
    float Melt;
    // the middle, half the length of the straight part, the radius
    float4 Shape[12];
};

// The distance to the nearest edge, less than 0 inside.
float outside(float2 p, uint shapes) {
    float d = 1000;
    EACH_SHAPE(i, shapes) {
        float2 away = p - Shape[i].xy;
        away.x -= clamp(away.x, -Shape[i].z, Shape[i].z);
        float one = length(away) - Shape[i].w;
        float close = max(Melt - abs(d - one), 0) / Melt;
        d = min(d, one) - close * close * Melt / 4;
    }
    return d;
}

float soft(float2 p, uint shapes) {
    p.y -= Below;
    return Dark * (1 - smoothstep(-Wide, Wide, outside(p, shapes)));
}

float4 effect(float2 p, uint shapes, float layer) {
    float4 shadow = float4(0, 0, 0, layer);
    if (!shapes) return shadow;
    float inside = saturate(.5 - outside(p, shapes) / FramePixel);
    return Fill * inside + shadow * (1 - inside);
}
