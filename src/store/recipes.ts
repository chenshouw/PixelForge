import { create } from 'zustand';
import type { RecipeDto } from '../types/ipc';

interface RecipeState {
  recipes: RecipeDto[];
  setRecipes: (recipes: RecipeDto[]) => void;
  upsertRecipe: (recipe: RecipeDto) => void;
}

export const useRecipeStore = create<RecipeState>((set) => ({
  recipes: [],
  setRecipes: (recipes) => set({ recipes }),
  upsertRecipe: (recipe) =>
    set((state) => {
      const index = state.recipes.findIndex((item) => item.id === recipe.id);
      if (index < 0) return { recipes: [...state.recipes, recipe] };
      const recipes = [...state.recipes];
      recipes[index] = recipe;
      return { recipes };
    }),
}));
