cbuffer PartonFrame : register(b0) {
    // the frame in units of 1/96 inch
    float2 FrameSize;
    // the side of one pixel in those units
    float FramePixel;
};
