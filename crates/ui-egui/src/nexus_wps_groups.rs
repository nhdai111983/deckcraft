//! NexusOffice: the name and icon of each tab's command groups, for the button a group folds into
//! when the strip has no room for it ([`super::fit_strip`]). Upstream's groups carry no name, so
//! they are listed here in the order [`crate::ribbon::tab_groups`] draws them; a test checks that
//! every tab draws as many groups as it names.

use crate::icons::Icon;

/// A group's icon and its name (an English key of the interface's catalogue).
pub(super) type Face = (Icon, &'static str);

/// The faces of `tab`'s groups, left to right; empty for a tab not listed (its groups then go to
/// the "…" panel without folding first).
pub(super) fn faces(tab: &str) -> &'static [Face] {
    match tab {
        "Home" => &[
            (Icon::Paste, "Clipboard"),
            (Icon::NewSlide, "Slides"),
            (Icon::FontColor, "Font"),
            (Icon::AlignLeft, "Paragraph"),
            (Icon::Picture, "Pictures"),
            (Icon::Shapes, "Draw Shapes"),
            (Icon::Search, "Editing"),
            (Icon::DesignIdeas, "Design Ideas"),
        ],
        "Insert" => &[
            (Icon::NewSlide, "Slides"),
            (Icon::Table, "Tables"),
            (Icon::Picture, "Images"),
            (Icon::Shapes, "Illustrations"),
            (Icon::Link, "Links"),
            (Icon::Comment, "Comments"),
            (Icon::TextBox, "Text"),
            (Icon::Symbol, "Symbols"),
            (Icon::Video, "Media"),
        ],
        "Draw" => &[(Icon::LassoSelect, "Select"), (Icon::Pen, "Pens"), (Icon::InkToShape, "Convert Ink")],
        "Design" => &[
            (Icon::Themes, "Themes"),
            (Icon::Variants, "Variants"),
            (Icon::Colors, "Customize Theme"),
            (Icon::SlideSize, "Slide Size"),
            (Icon::DesignIdeas, "Design Ideas"),
        ],
        "Transitions" => {
            &[(Icon::Preview, "Preview"), (Icon::Slide, "Transitions"), (Icon::EffectOptions, "Effect Options"), (Icon::Duration, "Timing")]
        }
        "Animations" => {
            &[(Icon::Preview, "Preview"), (Icon::AnimEntrance, "Animations"), (Icon::AddAnimation, "Add Animation"), (Icon::Duration, "Timing")]
        }
        "Slide Show" => {
            &[(Icon::PlayFromStart, "Start Show"), (Icon::SetUpShow, "Set Up"), (Icon::RehearseTimings, "Timings"), (Icon::Settings, "Options")]
        }
        "Record" => &[(Icon::Record, "Record"), (Icon::Help, "Help")],
        "Review" => &[
            (Icon::Spelling, "Proofing"),
            (Icon::Accessibility, "Accessibility"),
            (Icon::Language, "Language"),
            (Icon::Compare, "Compare"),
            (Icon::Comment, "Comments"),
        ],
        "View" => &[
            (Icon::ViewNormal, "Views"),
            (Icon::SlideMaster, "Master Views"),
            (Icon::Ruler, "Show"),
            (Icon::ZoomGlass, "Zoom"),
            (Icon::NewWindow, "Window"),
            (Icon::Palette, "Display"),
        ],
        "Shape Format" => &[
            (Icon::Shapes, "Shapes"),
            (Icon::ShapeFill, "Shape Styles"),
            (Icon::WordArt, "Decorative Text Styles"),
            (Icon::AltText, "Alt Text"),
            (Icon::Arrange, "Arrange"),
            (Icon::SlideSize, "Size"),
            (Icon::FormatBackground, "Format Pane"),
        ],
        "Picture Format" => &[
            (Icon::Corrections, "Adjust"),
            (Icon::QuickStyles, "Picture Styles"),
            (Icon::ShapeOutline, "Picture Border"),
            (Icon::Arrange, "Arrange"),
            (Icon::Crop, "Crop"),
            (Icon::SlideSize, "Size"),
        ],
        "Table Design" => &[
            (Icon::Table, "Table Options"),
            (Icon::QuickStyles, "Table Styles"),
            (Icon::Shading, "Shading"),
            (Icon::Borders, "Borders"),
            (Icon::Pencil, "Draw Table"),
        ],
        "Layout" => &[
            (Icon::InsertBelow, "Rows and Columns"),
            (Icon::MergeCells, "Merge"),
            (Icon::DistributeV, "Cell Size"),
            (Icon::AlignText, "Alignment"),
            (Icon::Arrange, "Arrange"),
        ],
        "Chart Design" => &[(Icon::Chart, "Chart"), (Icon::Arrange, "Arrange")],
        "SmartArt Design" => &[(Icon::Plus, "Add Shape"), (Icon::Layout, "Layouts"), (Icon::SmartArt, "Diagram Styles"), (Icon::Arrange, "Arrange")],
        "Playback" => &[(Icon::Play, "Play"), (Icon::Settings, "Options"), (Icon::Volume, "Volume")],
        "Slide Master" => &[
            (Icon::Layout, "Edit Master"),
            (Icon::HeaderFooter, "Placeholders"),
            (Icon::Table, "Insert Placeholder"),
            (Icon::Themes, "Themes"),
            (Icon::Close, "Close Master View"),
        ],
        "Handout Master" => &[
            (Icon::Layout, "Page Setup"),
            (Icon::HeaderFooter, "Placeholders"),
            (Icon::FormatBackground, "Background Styles"),
            (Icon::Close, "Close Master View"),
        ],
        "Notes Master" => &[(Icon::HeaderFooter, "Placeholders"), (Icon::FormatBackground, "Background Styles"), (Icon::Close, "Close Master View")],
        _ => &[],
    }
}
