struct FrameData
{
    float4x4 projection;
    float4x4 view;
    float4 lightPos;
};

struct PushConstants
{
    float4x4 model;
    FrameData *frame;
    uint32_t textureIndex;
    uint32_t _pad;
};

[[vk::push_constant]]
PushConstants pc;

struct VSInput
{
    float3 Pos;
    float3 Normal;
    float2 UV;
};

Sampler2D textures[];

struct VSOutput
{
    float4 Pos : SV_Position;
    float3 Normal;
    float2 UV;
    float3 LightVec;
    float3 ViewVec;
    nointerpolation uint32_t TextureIndex;
};

[shader("vertex")]
VSOutput main(VSInput input)
{
    VSOutput output;
    float4x4 viewModel = mul(pc.frame->view, pc.model);

    output.Normal = mul((float3x3)viewModel, input.Normal);
    output.UV = input.UV;
    output.Pos = mul(pc.frame->projection, mul(viewModel, float4(input.Pos, 1.0)));
    output.TextureIndex = pc.textureIndex;

    float4 fragPos = mul(viewModel, float4(input.Pos, 1.0));
    output.LightVec = pc.frame->lightPos.xyz - fragPos.xyz;
    output.ViewVec = -fragPos.xyz;
    return output;
}

[shader("fragment")]
float4 main(VSOutput input)
{
    // Phong
    float3 N = normalize(input.Normal);
    float3 L = normalize(input.LightVec);
    float3 V = normalize(input.ViewVec);
    float3 R = reflect(-L, N);
    float3 diffuse = max(dot(N, L), 0.0025);
    float3 specular = pow(max(dot(R, V), 0.0), 16.0) * 0.75;

    // Texture Sampling
    float3 color = textures[NonUniformResourceIndex(input.TextureIndex)].Sample(input.UV).rgb;
    return float4(diffuse * color.rgb + specular, 1.0);
}
