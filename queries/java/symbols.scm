; Methods
(method_declaration
  (modifiers)? @fn.vis
  name: (identifier) @fn.name
  body: (block) @fn.body) @fn.item

; Classes
(class_declaration
  (modifiers)? @class.vis
  name: (identifier) @class.name) @class.item

; Interfaces
(interface_declaration
  (modifiers)? @interface.vis
  name: (identifier) @interface.name) @interface.item

; Enums
(enum_declaration
  (modifiers)? @enum.vis
  name: (identifier) @enum.name) @enum.item
