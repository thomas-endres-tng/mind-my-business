<map version="0.2.0">
<!-- Hand-written legacy map for mind-my-business tests -->
<node CREATED="1200000000000" ID="ID_10" MODIFIED="1200000000500" TEXT="Garden">
<typeface name="SansSerif" size="20"/>
<auto-layout/>
<node CREATED="1200000001000" FOLDED="true" ID="ID_11" MODIFIED="1200000001000" POSITION="right" TEXT="Vegetables">
<edge COLOR="#309eff" STYLE="curved" WIDTH="8"/>
<typeface name="SansSerif" size="18"/>
<node CREATED="1200000002000" ID="ID_12" MODIFIED="1200000002000" TEXT="Tomatoes">
<sticker name="priority-1"/>
</node>
<node BACKGROUND_COLOR="#ffff00" CREATED="1200000003000" ID="ID_13" MODIFIED="1200000003000" TEXT="Beans"/>
</node>
<node COLOR="#990000" CREATED="1200000004000" ID="ID_14" MODIFIED="1200000004000" POSITION="left" TEXT="Flowers">
<backdrop/>
<connector target="ID_11" end="arrow" end-offset="20;0" id="C_15" start="none" start-offset="20;0"/>
<node CREATED="1200000005000" ID="ID_16" MODIFIED="1200000005000" TEXT="Tulips"/>
<node CREATED="1200000006000" ID="ID_17" MODIFIED="1200000006000">
<rich-text format="html"><html>
  <head>

  </head>
  <body>
    <p>
      Roses <i>(old html node)</i>
    </p>
  </body>
</html></rich-text>
</node>
</node>
<node CREATED="1200000007000" ID="ID_18" MODIFIED="1200000007000" POSITION="left" TEXT="Tools">
<field-layout name-width="49" value-width="49"/>
<field name="shed" value="north"/>
<node CREATED="1200000008000" ID="ID_19" MODIFIED="1200000008000" TEXT="Rake"/>
<node CREATED="1200000009000" ID="ID_19" MODIFIED="1200000009000" TEXT="Duplicate ID repaired on load"/>
<node CREATED="1200000010000" MODIFIED="1200000010000" TEXT="Missing ID repaired on load"/>
</node>
</node>
</map>
