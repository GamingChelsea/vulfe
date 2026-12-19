# **Vulfe**
Run the app with: 

    cargo run

Compile Slang shaders with

    slangc assets/shader.slang -target spirv -profile spirv_1_4 -emit-spirv-directly -matrix-layout-column-major -o assets/shader.spv

![Screenshot of the first working version of the renderer](https://i.imgur.com/eeQy0Tl.png)
