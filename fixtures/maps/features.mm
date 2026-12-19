<map version="mind-my-business 0.1.0">
<pins>
    <pin node="ID_1001" label="Budget" open-as-root="false"/>
</pins>
<node LOCALIZED_TEXT="new_mindmap" FOLDED="false" ID="ID_1000" CREATED="1700000000000" MODIFIED="1700000500000" shape="ellipse"><typeface size="18"/>
<theme name="default" background="#f9f9f8" scale="1.21">
    <settings palette="#808080ff,#ff0000ff,#0000ffff" label-placement="below" show-badges="true" auto-fit="false" based-on="starter"/>
    <labels separator="::"/>
<style-sheet>
<style-group name="base" shape="ellipse" uniform-shape="true" spacing="24">
<typeface size="24"/>
<style-group name="built-in" placement="right" shape="rounded">
<style name="default" key="S_1" badge-size="12" hyperlinks="false" color="#000000" shape="rounded" numbered="false" format="standard" align="default" child-layout="auto" border="1.9">
<connector shape="curve" color="#000000" width="2" opacity="200" dash="" label-size="9" label-font="SansSerif" target="S_1" start="none" end="arrow"/>
<typeface name="SansSerif" size="10" bold="false" strike="false" italic="false"/>
<description format="plain"/>
<note format="plain"/>
</style>
<style name="description"/>
<style name="labels">
<typeface size="10"/>
</style>
<style name="note" color="#000000" background="#ffffff" align="left"/>
<style name="floating">
<edge STYLE="hidden"/>
<backdrop color="#f0f0f0" shape="rounded"/>
</style>
</style-group>
<style-group name="custom" placement="right" shape="rounded">
<style name="Risk" color="#990000" background="#ffe5e5">
<typeface bold="true"/>
</style>
</style-group>
<style-group name="levels" placement="right" shape="rounded">
<style name="level-0" color="#000000" shape="ellipse">
<typeface size="18"/>
</style>
<style name="level-1" color="#0033ff">
<typeface size="16"/>
</style>
</style-group>
</style-group>
</style-sheet>
</theme>
<auto-color counter="4" rule="on-new-branch"/>
<auto-layout value="all"/>
<note format="html">
<html>
  <head>

  </head>
  <body>
    <p>
      Planning notes for the <b>spring release</b> &amp; its dependencies.
    </p>
    <ul>
      <li>
        Entities: &lt;tag&gt; &quot;quoted&quot; &#169; &#x263A;
      </li>
    </ul>
  </body>
</html>
</note>
<node TEXT="Budget" POSITION="bottom_or_right" ID="ID_1001" CREATED="1700000001000" MODIFIED="1700000002000" COLOR="#0033ff" BACKGROUND_COLOR="#e0f0ff" BACKGROUND_ALPHA="128" offset-x="16" offset-y="-4">
<edge COLOR="#ff0000" STYLE="bezier" WIDTH="3" DASH="dotted"/>
<sticker name="money"/>
<sticker name="check"/>
<backdrop color="#f0f0f0" shape="arc"/>
<field-layout name-width="80" value-width="120"/>
<field name="owner" value="Finance"/>
<field name="limit" value="12500" type="number" format="#,##0"/>
<field name="due" value="2024-03-31" type="date" format="yyyy-MM-dd"/>
<node TEXT="Hardware&#xa;second line&#x9;tabbed" ID="ID_1002" CREATED="1700000003000" MODIFIED="1700000004000" style="Risk">
<connector shape="curve" color="#000000" width="2" opacity="200" label-size="9" label-font="SansSerif" target="ID_1011" start-offset="40;0" end-offset="40;0" start="none" end="arrow"/>
<description hidden="true">
<html>
  <head>

  </head>
  <body>
    <p>
      Quotes pending from <i>two</i> vendors.
    </p>
  </body>
</html>
</description>
</node>
<node TEXT="Licenses" FOLDED="true" ID="ID_1003" CREATED="1700000005000" MODIFIED="1700000006000">
<node TEXT="Design tools" ID="ID_1004" CREATED="1700000007000" MODIFIED="1700000007000"/>
<node TEXT="CI minutes" ID="ID_1005" CREATED="1700000008000" MODIFIED="1700000008000">
<keep-open/>
</node>
</node>
</node>
<node TEXT="Milestones" POSITION="top_or_left" ID="ID_1010" CREATED="1700000010000" MODIFIED="1700000011000">
<edge COLOR="#0000ff" ALPHA="200"/>
<group-start/>
<node TEXT="Beta" ID="ID_1011" CREATED="1700000012000" MODIFIED="1700000013000" COLOR="#00aa00" ALPHA="128">
<reminder kind="date">
<schedule at="1711929600000" unit="day" period="1"/>
</reminder>
<rules>
<rule active="true" style="Risk" last="false">
<level-condition value="2" match-case="false" approximate="false" comparison="1" succeed="true"/>
</rule>
</rules>
<node TEXT="Feature freeze" ID="ID_1012" CREATED="1700000014000" MODIFIED="1700000014000">
<sticker name="flag"/>
</node>
<node TEXT="Release candidate" ID="ID_1013" CREATED="1700000015000" MODIFIED="1700000015000" labels="release::rc"/>
</node>
<node ID="ID_1014" CREATED="1700000016000" MODIFIED="1700000017000"><rich-text format="html">
<html>
  <head>

  </head>
  <body>
    <p>
      <b>Launch</b> <font color="#ff0000">party</font>
    </p>
  </body>
</html>
</rich-text>
</node>
<node TEXT="Retro" ID="ID_1015" CREATED="1700000018000" MODIFIED="1700000018000" href="https://example.invalid/retro"><![CDATA[raw character data kept verbatim]]></node>
</node>
<node TEXT="Grüße, 日本語, emoji 😀 and &amp; &lt; &gt;" POSITION="bottom_or_right" ID="ID_1020" CREATED="1700000020000" MODIFIED="1700000021000" FOLDED="FALSE">
<!-- a node-level comment -->
<node TEXT="Floating idea" ID="ID_1021" CREATED="1700000022000" MODIFIED="1700000022000" shape="rounded">
<floating/>
</node>
<node TEXT="Wrap-up" ID="ID_1022" CREATED="1700000023000" MODIFIED="1700000023000">
<aggregate/>
<keep-open/>
</node>
</node>
</node>
</map>
