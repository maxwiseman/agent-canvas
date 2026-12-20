#include <metal_stdlib>
using namespace metal;

using vec2 = float2;
using vec3 = float3;
using vec4 = float4;
#include "../../web/public/materials/portrait.glsl"

[[ stitchable ]] half4 renderAgent(float2 position, half4 source, float4 traits,
                                  float4 frame, float4 activity, float side) {
    float4 c = portrait(position / side, traits, frame, activity);
    return half4(half3(c.rgb * c.a), half(c.a)) * source.a;
}
