Compile Shader
slangc assets/shader.slang -target spirv -profile spirv_1_4 -emit-spirv-directly -matrix-layout-column-major -o assets/shader.spv

Run
cargo run