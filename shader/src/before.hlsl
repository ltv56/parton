cbuffer PartonFrame : register(b0) {
    // the frame in units of 1/96 inch
    float2 FrameSize;
    // the side of one pixel in those units
    float FramePixel;
};
// HLSL warns when two loops of a function use the same name, which is fine here.
#pragma warning(disable : 3078)
// Runs its body once for every shape in `shapes`, with the number of that shape in `i`.
#define EACH_SHAPE(i, shapes) \
    for (uint i##_left = (shapes), i = firstbitlow(i##_left); i##_left; \
         i##_left &= i##_left - 1, i = firstbitlow(i##_left))
