# OP Studio 3D Stage · 3D 舞台

[English](#start-with-a-stage) · [简体中文](#从舞台开始)

[Detailed stage controls and editable pavilion](./NATIVE_3D.md) · [可编辑的亭子示例](./examples/native-3d.op)

## Start with a stage

1. Click the cube on the toolbar. Select the new 3D layer and choose **Enter Stage**.
2. Add a box, sphere, cylinder, cone, torus or capsule. Select a part in Layers. Use the move, rotate and scale tools with the X, Y and Z handles. Drag the background to orbit.
3. Adjust the material and light. Hide a part to inspect the structure behind it, or lock a finished part to prevent accidental changes.
4. Save the editable source as an `.op` document. **Export GLB** exports visible geometry and materials as glTF 2.0, including skins and clips on [rigged stages](./NATIVE_3D.md#native-skeletal-animation). The stage camera, selection and axis handles stay in the editor.

### Measure between two points

Pause animation and turn off auto-spin. Choose **Measure distance** (the ruler) and click two points on the same part or on different parts. The three switches at the upper left enable vertex (square), edge midpoint (triangle) and circle center (crosshair) snapping independently. Hover to preview the target. Turn off all three for free surface picking. The fourth button fits small models in the measurement view.

Try the [four-hole panel](./examples/four-hole-panel.op). Fit the panel and click the centers of the two top holes. Expect 68 mm horizontally and 38 mm vertically between adjacent holes on the same face. The result appears beside the measured line when there is room. It gives the approximate 3D straight-line distance at GLB export scale (10 mm per stage unit). See [snap behavior and limitations](./NATIVE_3D.md#measure-distance).

Click another surface point to start over. Press Escape to clear the ruler and again to exit the stage. Measurements stay local and leave the document, undo history and exports unchanged.

### A prompt for GPT or another coding agent

Give the agent a copy of your document and the example below. Attach front, side, back and top views at the same scale if available. Work on the copy and inspect it from all four angles before replacing the original.

> Build a miniature bell tower. Use a cylinder for the stone plinth, red posts for the structure and a dark blue roof. Name every part and group them by level. Preserve the surrounding document. Write the stage as an editable OP Studio rectangle using the schema below. Start with the silhouette, then add the ridges and bells. Keep the front door as an independent part.

## 从舞台开始

1. 点击工具栏的立方体，选中新建的 3D 图层，选择「进入舞台」。
2. 添加方块、球体、圆柱、圆锥、圆环或胶囊。在图层里选中部件，切换移动、旋转或缩放工具，拖动 X、Y、Z 轴柄。拖动空白区域可以环绕查看。
3. 调整材质和光照。可以暂时隐藏遮挡视线的部件，也可以锁定已完成的部分。
4. 用 `.op` 保存可编辑的源文件。「导出 GLB」会把可见几何体和材质导出成 glTF 2.0 模型。已绑定的模型同时导出骨骼、权重和动作片段。舞台相机、选框和轴柄留在编辑器里。

### 两点测距

暂停动画、关闭自转，点击舞台工具栏的尺子图标「两点测距」。左上角的方框、三角形、圆形十字分别控制顶点、边中点和圆心捕捉。蓝色表示开启。靠近目标时会显示捕捉类型，选好第一点后，悬停在第二个目标上即可预览距离。关闭前三项可自由选取表面点。第四个按钮可以将小模型放大到适合测量的大小，再按一次恢复原视图。

打开[四孔面板示例](./examples/four-hole-panel.op)，进入测距，点击第四个按钮，再点同一面上两个孔的圆心。相邻孔的横向间距应为 68 mm，纵向间距应为 38 mm。空间足够时，读数显示在测量线旁。读数表示三维空间中的直线距离，按 GLB 导出比例换算，1 个舞台单位等于 10 毫米。示例是静态网格，实际板厚由网格顶点决定，右侧属性栏显示的是网格的缩放参数。

圆角方块使用标称尺寸计算理论顶点和边中点。自定义网格按边界、折痕和闭合圆环识别特征。圆心可能位于孔内的空白处。网格识别和尺寸读数均为近似值，交付加工前请核对原始尺寸。

再点一个表面点即可重新测量。按一次 Esc 清除测量，再按一次退出舞台。测量仅在本地显示，不写入文档、撤销历史或导出文件。

### 骨骼动画

已有骨架的模型可在右下角播放、暂停，点击动作名称切换片段。点击时间轴定位，再点击「骨架」选择关节。切换轴向并点 ±5° 可在当前位置写入旋转关键帧。打开「编辑绑定」可以更换骨骼、添加或移除混合层，调整影响强度并预览。点击「应用绑定」后可撤销，点击「取消」保留原绑定。「设为默认动作」可记住下次打开时播放的动作或暂停姿势。未绑定的简单模型可以用「创建骨架」开始。分级骨链、混合权重和完整示例见[骨骼格式说明](./NATIVE_3D.md#native-skeletal-animation)。

### 用图片建模

给能看图的模型附上参考图，输入「按这张图建模，在 3D 舞台生成分组可编辑的部件。用正侧面确定截面，转到 45° 检查厚度。调好材质后保留 .op，并导出 GLB」。只有单张图时，背面的形状需要推断。先看轮廓，再看配饰和材质。

[内置 image-to-3d 工作流](../crates/op-ai-skills/skills/knowledge/image-to-3d.md) 也能通过完整 MCP 的 `get_guidelines` 读取，主题为 `image-to-3d`。[命令行示例](NATIVE_3D.md#from-references-to-a-native-model) 演示如何用 `op 3d create` 创建吊坠、修改部件、输出预览图和 GLB。

在「材质」中，先用粗糙度调整亮斑宽度，用高光调整反射强度。清漆适合釉面，绒光适合布料，拉丝控制亮带的方向感。固定相机、改变灯位可以检查高光是否自然移动。

### 给 GPT 或编程助手的提示词

提供文档副本和下面的示例。如果有正、侧、背、顶四张等比例参考图，可以一并附上。逐个角度核对，再决定是否替换原稿。

> 做一座小钟楼，用圆柱做石台，红柱支撑深蓝色的屋顶。每个部件独立命名，按楼层分组，正门单独可选。保留文档里的其他内容，按下面的结构生成可编辑的 OP Studio 矩形图层。先搭轮廓，再细化屋脊和挂铃。

## Scene data · 场景数据

The rectangle’s `explain` string starts with `op:3d ` followed by JSON. Here is a minimal two-part document. Save it as `bell.op` and open it in OP Studio.

矩形图层的 `explain` 字符串以 `op:3d ` 开头，后面是 JSON。将下面的双部件示例保存为 `bell.op`，即可在 OP Studio 中打开。

```json
{
  "version": "1.0.0",
  "children": [{
    "type": "rectangle", "id": "tower", "name": "Bell tower",
    "x": 0, "y": 0, "width": 480, "height": 480,
    "explain": "op:3d {\"version\":1,\"parts\":[{\"id\":\"Base\",\"kind\":\"cylinder\",\"at\":[0,-50,0],\"size\":[158,20,158],\"color\":\"#8793A3\"},{\"id\":\"Column\",\"kind\":\"box\",\"at\":[0,10,0],\"size\":[60,100,60],\"color\":\"#BD4133\"}]}"
  }]
}
```

See [Model3d and Part](../crates/op-editor-core/src/model3d.rs) for validation and defaults and [Surface](../crates/op-editor-core/src/model_surface.rs) for mesh data. Each stage accepts up to 256 parts with unique IDs. Reference images guide the modeling process. They do not automatically produce geometry.
