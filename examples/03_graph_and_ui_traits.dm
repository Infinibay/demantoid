# Example 03: Composition without Inheritance (`trait` / `impl` / `via` / `any` / `enum`) + Graphs (`Pool`)
# Demonstrates:
# - Full separation of data (`struct`) and behavior (`trait` + `impl`)
# - Open heterogeneous collection (`Array[any Widget]`, without `Box::new` or global object-safety rules)
# - Closed sum without vtable (`enum UiNode` + `impl Widget for UiNode via variants`)
# - State/method delegation without inheritance (`impl Trait via @field` and `delegate ... to:`)
# - Tree with parent pointer (`Pool[Node]` + `Handle[Node]`, without `Rc<RefCell<T>>` or reference cycles)
# - Partial field borrows (`uses(@config)`) while iterating with `each_mut`
# - Safe lexical extension methods (`extend` + `using`)

module UiAndGraph

# --- 1. Lexical extension in Ruby Refinements style (100% static, 0 cost, 0 global monkey-patching) ---
module TextExt
  extend StrView
    def blank? -> Bool = self.trim.empty?
  end
end

using TextExt

# --- 2. Trait Composition: static by default vs explicit dynamic (`any`) ---
trait Drawable
  def draw(mut canvas: Canvas)
  def clone_self -> Self # Static-only method: does NOT block using `any Drawable` for `draw`!
end

trait Clickable
  def hit_test?(x: Int32, y: Int32) -> Bool
  def on_click!
end

# Composite trait alias (avoids repeating `Drawable + Clickable` in every signature)
trait InteractiveWidget = Drawable + Clickable

trait Timestamped
  def created_at -> Timestamp
  def touch!
end

# Reusable state (composition, not a base class)
struct AuditInfo
  created_at: Timestamp
  updated_at: Timestamp
end

impl Timestamped for AuditInfo
  def created_at -> Timestamp = @created_at
  def touch!
    @updated_at = Clock.now
  end
end

struct Button
  label: String
  x: Int32
  y: Int32
  clicks: UInt32
  audit: AuditInfo
  logger: Logger
end

# Delegates the entire trait in 1 line (no inheritance, no silent shadowing)
impl Timestamped for Button via @audit

impl Button
  delegate :info, :warn to: @logger

  def valid_label? -> Bool = !@label.blank?
end

impl Drawable for Button
  def draw(mut canvas: Canvas)
    canvas.draw_rect(@x, @y, 120, 32)
    canvas.draw_text(@x + 8, @y + 8, @label)
  end

  def clone_self -> Button = Button.new(
    label: @label.clone, x: @x, y: @y, clicks: @clicks,
    audit: @audit, logger: @logger
  )
end

impl Clickable for Button
  def hit_test?(px: Int32, py: Int32) -> Bool
    px >= @x && px <= @x + 120 && py >= @y && py <= @y + 32
  end

  def on_click!
    @clicks += 1
    touch!
    info("Button '#{@label}' clicked (#{@clicks})")
  end
end

struct Label
  text: String
  x: Int32
  y: Int32
end

impl Drawable for Label
  def draw(mut canvas: Canvas) = canvas.draw_text(@x, @y, @text)
  def clone_self -> Label = Label.new(text: @text.clone, x: @x, y: @y)
end

# Static polymorphism by default: accepts any type that behaves as `Drawable`
# without writing `impl Drawable` or `[T: Drawable]` generics.
def render_single(item: Drawable, mut canvas: Canvas)
  item.draw(mut canvas)
end

# OPEN heterogeneous collection (e.g. plugins): no `Box::new`, uses inline SOO in the array.
def build_plugin_toolbar(btn: Button, lbl: Label) -> Array[any Drawable]
  [take btn, take lbl]
end

# CLOSED collection (internal UI): 0 heap, 0 vtable, compiler-generated dispatch.
enum UiElement = Button | Label
impl Drawable for UiElement via variants

# --- 3. Scene tree with parent pointer (no `Rc<RefCell>`, no `<'a>`, no cycles) ---
struct SceneNode
  element: UiElement
  parent: Handle[SceneNode]?       # 8 bytes (idx: u32, gen: u32), Copy
  children: Array[Handle[SceneNode]]
end

struct ThemeConfig
  scale: Float32
  dark_mode: Bool
end

struct SceneTree
  config: ThemeConfig
  nodes: Pool[SceneNode]           # Contiguous in memory, O(1) removal with generation counter
  root: Handle[SceneNode]?
end

impl SceneTree
  def add_child!(parent_h: Handle[SceneNode], take elem: UiElement) -> Handle[SceneNode]?
    return nil unless @nodes.contains?(parent_h)
    child_h = @nodes.insert!(SceneNode.new(element: take elem, parent: parent_h, children: []))
    @nodes[parent_h].children.push!(child_h)
    child_h
  end

  def remove_subtree!(h: Handle[SceneNode])
    if node = @nodes.take!(h)
      node.children.each { |ch| remove_subtree!(ch) }
    end
  end

  # Partial field borrow (`uses(@config)`):
  # Allows calling `apply_theme_to` while mutably iterating `@nodes`!
  # (In Rust this requires destructuring `self` or breaking encapsulation.)
  pub def apply_theme_to(uses(@config), mut node: SceneNode)
    # Only reads `@config`, so it is disjoint from `mut @nodes`
    if @config.dark_mode
      # ... adjust contrast according to `@config.scale`
    end
  end

  pub def refresh_all!
    @nodes.each_mut do |_h, mut node|
      apply_theme_to(mut node) # Compiles cleanly without fighting the borrow checker!
    end
  end
end
